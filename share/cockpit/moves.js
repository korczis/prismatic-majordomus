// The moves an issue offers — start, verify, done — wherever a page renders the form: the
// Cockpit's issue page and the UI's intent workspace (I2781) load this one module. So do the
// UI's issue, milestone and intent inspectors, for their Implement action (I4880,
// `installImplement` below).
//
// The page is complete without this. Every move is printed with the command that makes
// it, and the buttons are rendered disabled, so a page whose script did not load offers
// nothing it cannot do.
//
// A move is started as an execution of the capability the form names, on the route the
// form names, and followed on the route the form names: this module knows no capability
// id and no path by heart. Whether a move is legal is not decided here either. The one
// capability that moves an issue refuses an illegal move and names what is in the way;
// this module shows that answer as it came, and reads the page again so that every status
// on it is the server's rather than the one the button promised.

import { api } from './api.js';

// a wait is bounded: an execution that has not finished in this many reads is reported
// as still running, with the link to its own page, and the page is not reloaded
const POLLS = 120;
const POLL_MS = 250;
const TERMINAL = ['succeeded', 'failed', 'cancelled'];

/** Wire one move form: its buttons start the capability it names and follow it to the end. */
export function install(form) {
  const issue = form.dataset.mjTransition;
  const capability = form.dataset.mjCapability;
  const start = form.dataset.mjStart;
  const follow = form.dataset.mjFollow;
  // the question comes from the descriptor's own effect classification, never from a list
  // of capability ids in this file
  const effect = (form.dataset.mjEffect || 'the repository').replace(/_/g, ' ');
  const output = form.querySelector('[data-mj-result]');
  const buttons = Array.from(form.querySelectorAll('button[data-mj-move]'));
  if (!issue || !capability || !start || !follow || buttons.length === 0) return;

  form.addEventListener('submit', (event) => event.preventDefault());
  for (const button of buttons) {
    button.disabled = false;
    button.addEventListener('click', () => move(button.dataset.mjMove));
  }

  async function move(transition) {
    if (!window.confirm('Moving ' + issue + ' (' + transition + ') is a ' + effect + '. Continue?')) {
      return;
    }
    for (const button of buttons) button.disabled = true; // a double click must not move twice
    show({ pending: 'starting ' + capability + ' (' + transition + ')' });
    const started = await api(start, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ capability, input: { issue, transition } }),
    });
    if (!started.ok || !started.body || !started.body.id) {
      show({ failed: started });
      for (const button of buttons) button.disabled = false;
      return;
    }
    const id = started.body.id;
    const page = started.body.links && started.body.links.cockpit;
    let execution = null;
    for (let i = 0; i < POLLS; i++) {
      const answer = await api(follow + '?id=' + encodeURIComponent(id), { method: 'GET' });
      execution = answer.ok ? answer.body : null;
      if (execution && TERMINAL.includes(execution.state)) break;
      await new Promise((resolve) => window.setTimeout(resolve, POLL_MS));
    }
    if (!execution || !TERMINAL.includes(execution.state)) {
      show({ running: id, page });
      return;
    }
    show({ execution, page });
    if (execution.state === 'succeeded') {
      window.setTimeout(() => window.location.reload(), 900);
    } else {
      for (const button of buttons) button.disabled = false;
    }
  }

  function show(state) {
    if (!output) return;
    output.textContent = '';
    const line = document.createElement('p');
    let ok = false;
    if (state.pending) {
      line.className = 'mj-alert mj-alert--info';
      line.textContent = state.pending;
    } else if (state.failed) {
      const error = state.failed.body && state.failed.body.error;
      line.className = 'mj-alert mj-alert--fail';
      line.textContent = error
        ? error.code + ': ' + error.message
        : 'the execution was not started (' + state.failed.status + ')';
    } else if (state.running) {
      line.className = 'mj-alert mj-alert--warn';
      line.textContent = 'execution ' + state.running + ' is still running; its page follows it';
    } else {
      const execution = state.execution;
      const out = execution.output || {};
      ok = execution.state === 'succeeded';
      line.className = 'mj-alert mj-alert--' + (ok ? 'ok' : 'fail');
      // `to` is the status derived from the record after the write: a `done` whose evidence
      // is missing answers VERIFY, and that is what is shown
      line.textContent = ok
        ? out.issue + ': ' + out.from + ' → ' + out.to + ' (' + out.field + ' stamped at ' + out.at + ')'
        : (execution.error && (execution.error.code + ': ' + execution.error.message)) ||
          'the move was ' + execution.state;
    }
    line.setAttribute('role', ok || state.pending ? 'status' : 'alert');
    output.appendChild(line);
    const page = state.page;
    if (page) {
      const link = document.createElement('a');
      link.className = 'mj-link';
      link.href = page;
      link.textContent = 'The execution';
      output.appendChild(link);
    }
  }
}

// Implement (I4880, revived from ADR 0225's move on a8ff99d9694): one execution per issue of
// the capability the panel names, on the route the panel names. The question is the server's,
// never a browser dialog's: the first request answers a preview — the issues it would start,
// each under its key, the ones it leaves and why, and a confirmation the server issued — and
// only a request carrying that confirmation starts. The keys are the server's too, so a second
// click, a second tab or a lost answer clicked again is answered the same executions.
//
// Each execution it answers is then followed live, here (I4882): one channel per execution on
// the one /events WebSocket, at the address the execution's own links name, through the
// Cockpit's one client (the page names it, `data-socket-lib`), which resumes from the last
// sequence it saw when the channel drops. Nothing is polled. Every typed event is rendered as
// it arrives: the run's output lines (bounded and scrubbed of credentials before they were
// events), its steps, and every other event as a line of its own, so an event type this build
// does not know is shown rather than dropped. The live panel offers what the run's state
// allows: Cancel while it has not ended (the execution's own `cancel` link), Retry placement
// while it is held queued (the same confirmed start again), Deliver once it succeeded
// (`executions.start` of the delivery capability the panel names, followed the same way), and
// Close. Every route and capability id is the execution's links' or the panel's.
//
// Nothing of a run is lost silently (I4885). Each event carries its sequence onto the page
// (`data-mj-run-seq`), so what was rendered is what a reconnection resumes from; a run whose
// outcome is not known offers Reconcile (the panel's `executions.reconcile` route: what the run
// left behind is read, and the findings and the outcome arrive on its channel), and a run that
// ended or whose outcome is not known offers Implement again: the same server-confirmed preview,
// for the run's issue, under its next attempt's key, which never answers the run before it.
//
// What it holds is bounded. A run's channel closes once the run has ended, an outcome that is
// not known included, so a reload of a finished run replays it and lets go. At most as many runs
// as the panel names (`data-mj-implement-follow-max`) are followed live at once; one beyond it
// is shown as the server rendered it, and its own page follows it. A run's lines and timeline
// keep the newest the server would replay of it (`data-mj-implement-bound`), and say when older
// ones left the page. A panel with a run followed stays the reader's (`aria-busy`), so the
// screen's refresh does not replace it; a panel replaced or removed all the same closes every
// channel it had open.

/** Wire one Implement panel: ask for the preview, show it, and start what it names once confirmed. */
export function installImplement(panel) {
  const kind = panel.dataset.mjImplement;
  const id = panel.dataset.mjImplementId;
  const start = panel.dataset.mjImplementStart;
  const capability = panel.dataset.mjImplementCapability || 'the capability';
  const ask = panel.querySelector('button[data-mj-implement-ask]');
  const holder = panel.querySelector('[data-mj-implement-preview]');
  if (!kind || !id || !start || !ask || !holder || 'mjWired' in panel.dataset) return;
  panel.dataset.mjWired = '';
  const run = panel.dataset.mjImplementRun;
  const delivery = panel.dataset.mjImplementDeliver;
  const reconciler = panel.dataset.mjImplementReconcile;
  // the work the panel names; Implement again names one run's issue, as a new attempt
  const own = { kind, id };
  let confirmedFor = own;
  // what bounds it: the lines and events a run keeps here, and the runs followed live at once
  const bound = Number(panel.dataset.mjImplementBound) || 0;
  const followMax = Number(panel.dataset.mjImplementFollowMax || FOLLOW_MAX);
  // the runs this panel follows, by execution id, and the confirmation they were started under
  const followed = new Map();
  let confirmation = null;
  ask.disabled = false;
  ask.addEventListener('click', () => preview(own));
  // a panel the page no longer holds — the screen's refresh replaced it, or a script removed
  // it — closes every channel it opened: nobody reads them any more
  const gone = new MutationObserver(() => {
    if (panel.isConnected) return;
    gone.disconnect();
    for (const live of followed.values()) hangUp(live);
  });
  gone.observe(document.body, { childList: true, subtree: true });
  // the runs this server already holds for the panel's issues, started before this page
  // loaded — in another tab, on an earlier visit, before a restart — followed and replayed as
  // one this tab started (I4883)
  for (const known of JSON.parse(panel.dataset.mjImplementKnown || '[]')) {
    watch(known.issue, known.execution, known.role || 'run');
  }

  async function preview(subject) {
    ask.disabled = true;
    // an open preview is the reader's: the screen's minute refresh leaves a busy panel alone
    panel.setAttribute('aria-busy', 'true');
    const what = (subject.again ? 'implementing again ' : 'implementing ') + subject.kind + ' ' + subject.id;
    say('info', 'asking ' + capability + ' what ' + what + ' would start');
    const answer = await api(start, post(subject));
    if (!answer.ok || !answer.body) return failed(answer);
    showPreview(answer.body, subject);
  }

  // Flowbite Pro's confirmation popup, adapted inline on the kit's classes: what would start,
  // what is left and why, what it does, and the two answers
  function showPreview(p, subject) {
    holder.textContent = '';
    const box = node('div', 'mj-alert mj-alert--info');
    box.setAttribute('role', 'group');
    box.setAttribute('aria-label', 'Confirm Implement ' + subject.id);
    const n = p.admitted.length;
    const work = subject.kind + ' ' + subject.id + (subject.again ? ' again' : '');
    const issues = n + (n === 1 ? ' issue' : ' issues');
    const title = n ? 'Implement ' + issues + ' of ' + work + '?' : 'Nothing of ' + work + ' can start now.';
    box.appendChild(node('p', 'mj-ui-detail-title', title));
    box.appendChild(list(p.admitted.map((a) => a.issue + ' ' + a.title + ' (key ' + a.idempotency_key + ', branch ' + a.branch + ')'), 'data-mj-implement-admitted'));
    if (p.left.length) {
      box.appendChild(node('p', 'mj-muted', 'Left now:'));
      box.appendChild(list(p.left.map((l) => l.issue + ': ' + l.why), 'data-mj-implement-left'));
    }
    box.appendChild(node('p', 'mj-muted', p.does + ' (' + p.effect.replace(/_/g, ' ') + ')'));
    const actions = node('div', 'mj-ui-badges');
    if (p.confirmation) {
      const yes = node('button', 'mj-btn mj-btn--accent', 'Yes, implement');
      yes.type = 'button';
      yes.dataset.mjImplementConfirm = '';
      yes.addEventListener('click', () => confirmed(p.confirmation.token, actions, subject));
      actions.appendChild(yes);
    }
    const no = node('button', 'mj-btn', p.confirmation ? 'No, cancel' : 'Close');
    no.type = 'button';
    no.dataset.mjImplementCancel = '';
    no.addEventListener('click', () => settle(true));
    actions.appendChild(no);
    box.appendChild(actions);
    holder.appendChild(box);
  }

  async function confirmed(token, actions, subject) {
    // a double click sends one request; a second tab sends its own, answered the same runs
    for (const b of actions.querySelectorAll('button')) b.disabled = true;
    say('info', 'starting what the server confirmed');
    const answer = await api(start, post({ ...subject, confirmation: token }));
    if (!answer.ok || !answer.body) return failed(answer);
    holder.textContent = '';
    const runs = answer.body.started || [];
    const box = node('div', 'mj-alert mj-alert--ok');
    box.setAttribute('role', 'status');
    box.appendChild(node('p', 'mj-ui-detail-title', runs.length + (runs.length === 1 ? ' execution' : ' executions')));
    const ids = [];
    const ul = node('ul', 'mj-list');
    for (const run of runs) {
      const execution = run.execution || {};
      ids.push(execution.id);
      const li = node('li', '', run.issue + ': ' + run.standing + ' ');
      const link = node('a', 'mj-link', execution.id);
      link.href = (execution.links && execution.links.cockpit) || '#';
      li.appendChild(link);
      if (run.pending) li.appendChild(node('span', 'mj-muted', ' (' + run.pending + ')'));
      ul.appendChild(li);
    }
    box.appendChild(ul);
    if ((answer.body.left || []).length) {
      box.appendChild(list(answer.body.left.map((l) => l.issue + ': ' + l.why), 'data-mj-implement-left'));
    }
    holder.dataset.mjImplementExecutions = ids.join(' ');
    holder.appendChild(box);
    settle(false);
    confirmation = token;
    confirmedFor = subject;
    for (const r of runs) watch(r.issue, r.execution || {}, 'run');
  }

  // Flowbite Pro's activity timeline beside a terminal card, adapted on the kit's classes: one
  // block per execution, its state and its channel as badges, its steps and events as a
  // timeline, its output as lines, and the answers its state allows
  async function watch(label, execution, role) {
    if (!execution.id) return;
    // one already followed (a run started before the page loaded, I4883) offers what this start
    // now allows: Retry placement once the server confirmed it
    const known = followed.get(execution.id);
    if (known) {
      panel.setAttribute('aria-busy', 'true'); // still the reader's, as below
      return become(known, known.state);
    }
    const block = node('section', 'mj-ui-detail');
    block.dataset.mjRun = execution.id;
    block.dataset.mjRunRole = role;
    block.setAttribute('aria-label', 'Run ' + execution.id + ' of ' + label);
    const head = node('div', 'mj-ui-badges');
    // the key says which attempt it is: implementing again never answers the run before it
    const key = execution.idempotency_key ? ' · ' + execution.idempotency_key : '';
    const named = label + ' · ' + execution.capability + ' · ' + execution.id + key;
    head.appendChild(node('span', 'mj-ui-mono mj-muted', named));
    const badge = node('span', 'mj-badge');
    badge.dataset.mjRunState = '';
    const channel = node('span', 'mj-badge mj-badge--offline', 'connecting');
    channel.dataset.mjRunChannel = '';
    head.append(badge, channel);
    const timeline = node('ol', 'mj-timeline');
    timeline.dataset.mjRunSteps = '';
    const output = node('pre', 'mj-pre');
    output.dataset.mjRunOutput = '';
    output.setAttribute('aria-live', 'polite');
    const said = node('p', 'mj-muted');
    said.dataset.mjRunSaid = '';
    said.setAttribute('role', 'status');
    const actions = node('div', 'mj-ui-badges');
    actions.dataset.mjRunActions = '';
    // said once older lines or events left the page for the newest the bound keeps
    const trimmed = node('p', 'mj-ui-dim');
    trimmed.dataset.mjRunTrimmed = '';
    trimmed.hidden = true;
    block.append(head, trimmed, timeline, output, said, actions);
    runsArea().appendChild(block);
    const links = execution.links || {};
    const live = {
      block, badge, channel, timeline, output, said, actions, trimmed, label, role, links,
      // the last event the server held when it answered this run, and the last one shown here
      through: execution.last_sequence || 0, seen: 0, ended: false,
    };
    followed.set(execution.id, live);
    panel.setAttribute('aria-busy', 'true'); // a followed run is the reader's until closed
    become(live, execution.state);
    // a run another node runs, followed through this one (I4884): read-only here, and its
    // links name that node, where it is cancelled or delivered
    const origin = links.origin;
    if (origin) {
      block.dataset.mjRunRelayed = origin.runtime;
      tell(live, 'relayed read-only from ' + (origin.name || origin.runtime)
        + ': it is cancelled or delivered on that node');
    }
    return connect(live);
  }

  // follow a run live from the last event shown of it: from its start when the panel first shows
  // it, and from there when a reconciliation has more to say of one that was let go
  async function connect(live) {
    const id = live.block.dataset.mjRun;
    let client = null;
    try {
      client = await import(document.body.dataset.socketLib);
    } catch (e) {
      // a page that names no client, or a snapshot: the execution's own page follows it
    }
    const none = 'no live channel on this page: the execution\'s own page follows it';
    if (!client || !live.links.websocket) return tell(live, none);
    if (Array.from(followed.values()).filter((l) => l.socket).length >= followMax) {
      return tell(live, 'not followed live: this panel follows ' + followMax
        + ' runs at once, and the execution\'s own page follows this one');
    }
    live.socket = client.follow(resumed(live.links.websocket, live.seen), {
      message: (frame) => {
        render(live, frame);
        if (typeof frame.sequence !== 'number') return;
        live.seen = frame.sequence;
        // the channel lets go once it said the run ended and everything the server held of it is
        // shown: an outcome not known that was reconciled since is followed by what was found
        if (STATE_OF[frame.type]) live.ended = ENDED.includes(STATE_OF[frame.type]);
        if (live.ended && live.seen >= live.through) hangUp(live);
      },
      state: (state) => {
        live.channel.className = 'mj-badge mj-badge--' + state;
        live.channel.textContent = state;
      },
      // what the bound dropped before the replay is said by its sequences (I4883)
      ready: (data) => {
        for (const gone of (data.dropped || []).filter((d) => d.execution_id === id)) {
          live.block.dataset.mjRunDropped = gone.from + '-' + gone.to;
          tell(live, 'events ' + gone.from + ' to ' + gone.to
            + ' of this run were dropped by the bound; it is shown from ' + (gone.to + 1));
        }
      },
      // a reconnection resumes from the cursor; a gap no replay fills is said
      resync: (why) => why !== 'reconnect'
        && tell(live, 'the channel said ' + why + ': the execution\'s own page holds its history'),
    });
  }

  function render(live, frame) {
    const d = frame.data || {};
    if (frame.type === 'execution.log') {
      const marked = d.stream === 'stderr' ? 'mj-status--stderr' : '';
      const line = node('span', marked, d.message + '\n');
      line.dataset.mjRunLine = d.stream;
      line.dataset.mjRunSeq = frame.sequence;
      live.output.appendChild(line);
      keep(live, live.output);
      return;
    }
    if (frame.type === 'execution.step.completed') {
      const step = live.timeline.querySelector('[data-mj-run-step="' + CSS.escape(d.name) + '"]')
        || entry(live, frame, d.name);
      step.dataset.mjRunStepState = d.ok ? 'ok' : 'failed';
      const ended = (d.ok ? 'done' : 'not done') + (d.detail ? ': ' + d.detail : '');
      step.querySelector('.mj-timeline-body').appendChild(node('span', 'mj-muted', ended));
      return;
    }
    const item = entry(live, frame, frame.type === 'execution.step.started' ? d.name : '');
    item.querySelector('.mj-timeline-body').appendChild(node('span', 'mj-muted', summaryOf(d)));
    const state = STATE_OF[frame.type];
    if (state) become(live, state);
  }

  // one timeline item: what happened, and when
  function entry(live, frame, step) {
    const li = node('li', 'mj-timeline-item');
    li.dataset.mjRunEvent = frame.type;
    // a control frame of the channel (`stream.resynced`) has no sequence, and says none
    if (typeof frame.sequence === 'number') li.dataset.mjRunSeq = frame.sequence;
    if (step) li.dataset.mjRunStep = step;
    const dot = node('span', 'mj-timeline-dot');
    dot.setAttribute('aria-hidden', 'true');
    const body = node('div', 'mj-timeline-body');
    const title = (frame.data && frame.data.title) || frame.type.replace(/^execution\./, '');
    body.appendChild(node('span', 'mj-timeline-title', title));
    const when = node('time', 'mj-timeline-when', String(frame.timestamp || '').slice(11, 19));
    when.setAttribute('datetime', frame.timestamp || '');
    li.append(dot, body, when);
    live.timeline.appendChild(li);
    keep(live, live.timeline);
    return li;
  }

  // the newest `bound` entries of a run's lines or timeline; the page says when older ones left
  function keep(live, list) {
    if (!bound || list.children.length <= bound) return;
    while (list.children.length > bound) list.firstElementChild.remove();
    live.block.dataset.mjRunKept = String(bound);
    live.trimmed.hidden = false;
    live.trimmed.textContent = 'Older lines and events of this run were dropped from this page: it '
      + 'keeps the newest ' + bound + ' of each, as many as the server replays. The execution\'s '
      + 'own page holds its history.';
  }

  // stop following a run live; its block stays until it is closed
  function hangUp(live) {
    if (live.socket) live.socket.close();
    live.socket = null;
  }

  // the run's state, said by its badge, and the answers it allows
  function become(live, state) {
    live.state = state;
    live.badge.className = 'mj-badge mj-badge--' + (state === 'unknown_outcome' ? 'unknown' : state);
    live.badge.textContent = state;
    live.block.dataset.mjRunState = state;
    const stopped = 'cancelled: the worker was stopped; the timeline says where its claim stands';
    if (state === 'cancelled') tell(live, stopped);
    live.actions.textContent = '';
    const offers = [
      ['Cancel', 'cancel', live.links.cancel && !ENDED.includes(state), () => cancel(live)],
      ['Retry placement', 'retry', live.role === 'run' && state === 'queued' && confirmation,
        () => retry(live)],
      ['Deliver', 'deliver', live.role === 'run' && state === 'succeeded' && run && delivery,
        () => deliver(live)],
      ['Reconcile', 'reconcile', live.role === 'run' && state === 'unknown_outcome' && reconciler,
        () => reconcile(live)],
      ['Implement again', 'again', live.role === 'run' && ENDED.includes(state),
        () => preview({ kind: 'issue', id: live.label, again: true })],
      ['Close', 'close', true, () => close(live)],
    ];
    for (const [text, name, , act] of offers.filter((o) => o[2])) {
      const tone = name === 'close' ? '' : ' mj-btn--accent';
      const button = node('button', 'mj-btn mj-btn--sm' + tone, text);
      button.type = 'button';
      button.dataset.mjRunAct = name;
      button.addEventListener('click', async () => {
        button.disabled = true; // one click, one request
        await act();
        button.disabled = false;
      });
      live.actions.appendChild(button);
    }
  }

  async function cancel(live) {
    const answer = await api(live.links.cancel, post({ id: live.block.dataset.mjRun }));
    // the run's own end may have arrived first, and is what the panel keeps saying then
    const asked = answer.ok ? 'cancel asked: the run says when it has stopped' : refusal(answer);
    if (!answer.ok || !ENDED.includes(live.state)) tell(live, asked);
  }

  // the same confirmed start again: a run still held is placed if a worker has room now
  async function retry(live) {
    const answer = await api(start, post({ ...confirmedFor, confirmation }));
    const runs = (answer.body && answer.body.started) || [];
    const again = runs.find((r) => (r.execution || {}).id === live.block.dataset.mjRun);
    const why = again && again.pending ? ' (' + again.pending + ')' : '';
    tell(live, again ? 'placement asked again: ' + again.standing + why : refusal(answer));
  }

  // read what the run left behind and settle an outcome that is not known: what was found is
  // said here, and the findings and the outcome arrive on the run's channel as its events
  async function reconcile(live) {
    const answer = await api(reconciler, post({ id: live.block.dataset.mjRun }));
    const found = answer.ok && answer.body ? 'reconciled: ' + answer.body.outcome + ': ' + answer.body.found.join('; ') : refusal(answer);
    tell(live, found);
    // its channel was let go when its outcome was not known: what was found is read from there,
    // up to the last event the run holds now
    if (!answer.ok || live.socket) return;
    const now = answer.body.execution || {};
    live.through = now.last_sequence || live.through;
    if (live.through > live.seen) await connect(live);
  }

  async function deliver(live) {
    const input = { execution: live.block.dataset.mjRun };
    const answer = await api(run, post({ capability: delivery, input }));
    if (!answer.ok || !answer.body) return tell(live, refusal(answer));
    tell(live, 'delivery started: ' + answer.body.id);
    watch('delivery of ' + live.label, answer.body, 'delivery');
  }

  // close one run's block and its channel; the run itself goes on, and its own page follows it
  function close(live) {
    hangUp(live);
    followed.delete(live.block.dataset.mjRun);
    live.block.remove();
    if (!followed.size) panel.setAttribute('aria-busy', 'false');
  }

  function tell(live, text) {
    live.said.textContent = text;
  }

  // the place the followed runs are shown, below the preview, made once
  function runsArea() {
    let area = panel.querySelector('[data-mj-implement-runs]');
    if (!area) {
      area = node('div', '');
      area.dataset.mjImplementRuns = '';
      panel.appendChild(area);
    }
    return area;
  }

  function failed(answer) {
    say('fail', refusal(answer));
    settle(false);
  }

  // the preview is done with; `clear` drops what it shows. The panel is the screen's again only
  // when no run is followed in it: a followed run stays the reader's until it is closed
  function settle(clear) {
    if (clear) holder.textContent = '';
    ask.disabled = false;
    panel.setAttribute('aria-busy', String(followed.size > 0));
  }

  function say(tone, text) {
    holder.textContent = '';
    const line = node('p', 'mj-alert mj-alert--' + tone, text);
    line.setAttribute('role', tone === 'fail' ? 'alert' : 'status');
    holder.appendChild(line);
  }
}

// how many runs a panel follows live at once when it names no number of its own: each is a
// channel of the server's, which serves a bounded number for every tab together
const FOLLOW_MAX = 8;

// what each typed event says of the run's state, in the server's own words (`ExecutionState`);
// one this build does not know changes nothing
const STATE_OF = {
  'execution.queued': 'queued',
  'execution.started': 'running',
  'execution.cancelling': 'cancelling',
  'execution.completed': 'succeeded',
  'execution.failed': 'failed',
  'execution.cancelled': 'cancelled',
  'execution.refused': 'refused',
  'execution.unknown_outcome': 'unknown_outcome',
};
// the states after which nothing more is followed live: the final ones, and an outcome that is
// not known, which only a reconciliation moves on and the execution's own page shows
const ENDED = ['succeeded', 'failed', 'cancelled', 'refused', 'unknown_outcome'];

// the channel's path resumed after `seen`, the last event shown; untouched before the first
function resumed(path, seen) {
  if (!seen) return path;
  const url = new URL(path, window.location.href);
  url.searchParams.set('after', String(seen));
  return url.pathname + url.search;
}

// one line for any event's data: the fields a reader looks for, whichever the event carries
function summaryOf(d) {
  const error = d.error ? d.error.code + ': ' + d.error.message : '';
  const progress = d.current !== undefined ? d.current + (d.total ? '/' + d.total : '') : '';
  const output = d.output || {};
  return [d.code, d.standing, d.holder, d.by, progress, d.summary, d.message, d.detail, error,
    output.ended, output.url]
    .filter((v) => v !== undefined && v !== null && v !== '').join(' · ');
}

function refusal(answer) {
  const error = answer.body && answer.body.error;
  return error ? error.code + ': ' + error.message : 'not answered (' + answer.status + ')';
}

function post(body) {
  return { method: 'POST', headers: { 'Content-Type': 'application/json' }, body: JSON.stringify(body) };
}

function node(tag, className, text) {
  const n = document.createElement(tag);
  if (className) n.className = className;
  if (text !== undefined) n.textContent = text;
  return n;
}

function list(lines, marker) {
  const ul = node('ul', 'mj-list');
  ul.setAttribute(marker, '');
  for (const line of lines) ul.appendChild(node('li', '', line));
  return ul;
}

/** Wire every move form and every Implement panel under `root`. */
export function installAll(root = document) {
  for (const form of root.querySelectorAll('[data-mj-transition]')) install(form);
  for (const panel of root.querySelectorAll('[data-mj-implement]')) installImplement(panel);
}
