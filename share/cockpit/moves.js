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
// click, a second tab or a lost answer clicked again is answered the same executions. The run
// is not waited for here: each execution's own page follows it, and this links there.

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
  ask.disabled = false;
  ask.addEventListener('click', preview);

  async function preview() {
    ask.disabled = true;
    // an open preview is the reader's: the screen's minute refresh leaves a busy panel alone
    panel.setAttribute('aria-busy', 'true');
    say('info', 'asking ' + capability + ' what implementing ' + kind + ' ' + id + ' would start');
    const answer = await api(start, post({ kind, id }));
    if (!answer.ok || !answer.body) return failed(answer);
    showPreview(answer.body);
  }

  // Flowbite Pro's confirmation popup, adapted inline on the kit's classes: what would start,
  // what is left and why, what it does, and the two answers
  function showPreview(p) {
    holder.textContent = '';
    const box = node('div', 'mj-alert mj-alert--info');
    box.setAttribute('role', 'group');
    box.setAttribute('aria-label', 'Confirm Implement ' + id);
    const n = p.admitted.length;
    box.appendChild(
      node('p', 'mj-ui-detail-title', n
        ? 'Implement ' + n + (n === 1 ? ' issue' : ' issues') + ' of ' + kind + ' ' + id + '?'
        : 'Nothing of ' + kind + ' ' + id + ' can start now.'),
    );
    box.appendChild(list(p.admitted.map((a) => a.issue + ' ' + a.title + ' (key ' + a.idempotency_key + ', branch ' + a.branch + ')'), 'data-mj-implement-admitted'));
    if (p.left.length) {
      box.appendChild(node('p', 'mj-ui-dim', 'Left now:'));
      box.appendChild(list(p.left.map((l) => l.issue + ': ' + l.why), 'data-mj-implement-left'));
    }
    box.appendChild(node('p', 'mj-ui-dim', p.does + ' (' + p.effect.replace(/_/g, ' ') + ')'));
    const actions = node('div', 'mj-ui-badges');
    if (p.confirmation) {
      const yes = node('button', 'mj-btn mj-btn--accent', 'Yes, implement');
      yes.type = 'button';
      yes.dataset.mjImplementConfirm = '';
      yes.addEventListener('click', () => confirmed(p.confirmation.token, actions));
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

  async function confirmed(token, actions) {
    // a double click sends one request; a second tab sends its own, answered the same runs
    for (const b of actions.querySelectorAll('button')) b.disabled = true;
    say('info', 'starting what the server confirmed');
    const answer = await api(start, post({ kind, id, confirmation: token }));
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
      if (run.queued_because) li.appendChild(node('span', 'mj-ui-dim', ' (' + run.queued_because + ')'));
      ul.appendChild(li);
    }
    box.appendChild(ul);
    if ((answer.body.left || []).length) {
      box.appendChild(list(answer.body.left.map((l) => l.issue + ': ' + l.why), 'data-mj-implement-left'));
    }
    holder.dataset.mjImplementExecutions = ids.join(' ');
    holder.appendChild(box);
    settle(false);
  }

  function failed(answer) {
    const error = answer.body && answer.body.error;
    say('fail', error ? error.code + ': ' + error.message : 'not answered (' + answer.status + ')');
    settle(false);
  }

  // the panel is the screen's again; `clear` drops what it shows
  function settle(clear) {
    if (clear) holder.textContent = '';
    ask.disabled = false;
    panel.setAttribute('aria-busy', 'false');
  }

  function say(tone, text) {
    holder.textContent = '';
    const line = node('p', 'mj-alert mj-alert--' + tone, text);
    line.setAttribute('role', tone === 'fail' ? 'alert' : 'status');
    holder.appendChild(line);
  }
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
