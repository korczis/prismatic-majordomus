// Keeps a drawn widget current, in the UI and in an MCP Apps host (I5326).
//
// `<mj-widget>` holds a drawing the server made (`ui::widgets::draw`). This script adds no
// markup of its own: it asks `widgets.read` for a newer drawing when something changed, swaps
// the parts that differ, and carries the calls of the drawing's forms. It knows no widget and
// no capability; a form's call travels with the form as data. Two transports carry it all:
//
//   browser   fetch to this server's own routes; the live channel says when to read again
//   MCP host  the MCP Apps bridge (specification 2026-01-26): JSON-RPC over postMessage, and
//             every read and call is a `tools/call` the host carries out under its own consent
//
// The file is a classic script, so that the MCP document can hold it inline; it must not
// contain a closing script tag.
(() => {
  'use strict';

  const PROTOCOL = '2026-01-26';
  const READ_TOOL = 'majordomus_widget';
  const ABOUT = '/api/v1/capability?id=widgets.read';
  let offered = false;
  const CHANNEL = '/events?follow=blackboard&frames=snapshot';
  // a burst of changes is read once, and a host that streams nothing is asked this often
  const SETTLE_MS = 1000;
  const POLL_MS = 20000;
  // a host that never sends the result of the call that opened the frame is not waited for
  const FIRST_MS = 10000;
  // and one that never answers a call fails that call, so the widget goes on and says so
  const ANSWER_MS = 60000;

  const SAID = {
    connecting: 'Connecting',
    live: 'Live',
    reconnecting: 'Reconnecting; this is the last state read',
    offline: 'Disconnected; this is the last state read',
    polling: 'Read again every 20 seconds',
  };

  function token() {
    const bytes = window.crypto.getRandomValues(new Uint8Array(16));
    return Array.from(bytes, (b) => b.toString(16).padStart(2, '0')).join('');
  }

  // ------------------------------------------------------------------ the browser

  function browserTransport(element) {
    // a page has no session of its own, so it names one, kept for the life of the tab
    const key = 'mj-widget-session';
    let session = null;
    try {
      session = window.sessionStorage.getItem(key);
      if (!session) {
        session = `ui-${token().slice(0, 8)}`;
        window.sessionStorage.setItem(key, session);
      }
    } catch (e) {
      session = session || `ui-${token().slice(0, 8)}`; // a browser that keeps nothing
    }
    const answer = async (response) => {
      const body = await response.json().catch(() => null);
      if (response.ok) return body;
      throw new Error((body && body.error && body.error.message) || `HTTP ${response.status}`);
    };
    return {
      identity: session,
      ready: async () => null,
      read(input) {
        const url = new URL(element.dataset.read, window.location.href);
        for (const [name, value] of Object.entries(input)) url.searchParams.set(name, value);
        return fetch(url, { headers: { Accept: 'application/json' } }).then(answer);
      },
      call(action, input) {
        return fetch(action.path, {
          method: 'POST',
          headers: { 'Content-Type': 'application/json', Accept: 'application/json' },
          body: JSON.stringify(input),
        }).then(answer);
      },
      follow(changed, state) {
        let channel = null;
        let closed = false;
        state('connecting');
        import(document.body.dataset.socketLib).then((socket) => {
          if (closed) return;
          channel = socket.follow(CHANNEL, {
            message: (frame) => { if (frame.type === 'blackboard.snapshot') changed(); },
            resync: changed,
            state: (name) => {
              state(name);
              if (name === socket.LIVE) changed();
            },
          });
        }).catch(() => state('offline'));
        return () => {
          closed = true;
          if (channel) channel.close();
        };
      },
      resized() {},
      /** On the widget's own page the address names what is shown, so a reload shows it again. */
      chosen(subject) {
        if (!('addressed' in element.dataset)) return;
        const here = new URL(window.location.href);
        here.searchParams.set('subject', subject);
        window.history.replaceState(null, '', here);
      },
    };
  }

  // ------------------------------------------------------------------ an MCP Apps host

  function hostTransport(element) {
    const waiting = new Map();
    let next = 1;
    let first = null;
    const opened = new Promise((resolve) => { first = resolve; });
    const send = (message) => window.parent.postMessage({ jsonrpc: '2.0', ...message }, '*');
    const request = (method, params) => new Promise((resolve, reject) => {
      const id = next;
      next += 1;
      waiting.set(id, { resolve, reject });
      setTimeout(() => {
        if (waiting.delete(id)) reject(new Error('The host did not answer.'));
      }, ANSWER_MS);
      send({ id, method, params });
    });
    const context = (given) => {
      if (!given || !given.theme) return;
      document.documentElement.classList.toggle('dark', given.theme === 'dark');
      document.documentElement.style.colorScheme = given.theme;
    };
    const value = (result) => {
      const said = (result.content || []).filter((c) => c.type === 'text').map((c) => c.text);
      if (result.isError) throw new Error(said.join(' ') || 'The call failed.');
      return result.structuredContent || (said.length ? JSON.parse(said[0]) : null);
    };
    const told = {
      'ui/notifications/tool-result': (params) => first(params),
      'ui/notifications/host-context-changed': context,
    };
    const asked = {
      'ui/resource-teardown': () => element.stop(),
      ping: () => {},
    };
    window.addEventListener('message', (event) => {
      // the frame has one parent, and only it may speak
      if (event.source !== window.parent || !event.data || event.data.jsonrpc !== '2.0') return;
      const { id, method, params, result, error } = event.data;
      if (!method) {
        const request_ = waiting.get(id);
        waiting.delete(id);
        if (!request_) return;
        if (error) request_.reject(new Error(error.message));
        else request_.resolve(result);
      } else if (id === undefined) {
        if (told[method]) told[method](params);
      } else if (asked[method]) {
        asked[method]();
        send({ id, result: {} });
      } else {
        send({ id, error: { code: -32601, message: 'method not found' } });
      }
    });
    const call = (name, input) => request('tools/call', { name, arguments: input }).then(value);
    return {
      identity: null, // the host's MCP session is the identity, and the server knows it
      async ready() {
        const info = { name: 'majordomus-widget', version: '1' };
        const answer = await request('ui/initialize', {
          protocolVersion: PROTOCOL,
          // the specification's example names it clientInfo, the hosts' own SDK appInfo
          clientInfo: info,
          appInfo: info,
          appCapabilities: {},
        });
        context(answer && answer.hostContext);
        send({ method: 'ui/notifications/initialized' });
        const late = new Promise((resolve) => { setTimeout(() => resolve(null), FIRST_MS); });
        const result = await Promise.race([opened, late]);
        return result ? value(result) : null;
      },
      read: (input) => call(READ_TOOL, input),
      call: (action, input) => call(action.tool, input),
      follow(changed, state) {
        // the frame may open no connection of its own, so the host is asked again
        state('polling');
        const timer = setInterval(() => {
          if (document.visibilityState === 'visible') changed();
        }, POLL_MS);
        return () => clearInterval(timer);
      },
      resized() {
        send({
          method: 'ui/notifications/size-changed',
          params: {
            width: Math.ceil(document.documentElement.scrollWidth),
            height: Math.ceil(element.getBoundingClientRect().height),
          },
        });
      },
      chosen() {}, // the frame has no address of its own
    };
  }

  // ------------------------------------------------------------------ a browser's own agent

  /**
   * Offer the page's reading of a widget to an agent in the browser (WebMCP), where the browser
   * has that. The name, the words and the schemas are the registry's own answer about the
   * capability. Only the reading is offered: a write stays a click of the person at the page.
   */
  async function offer(read) {
    // the specification of 2026-12-18 names it toolManager; Chrome 159 has it on the document
    const tools = window.toolManager || document.modelContext;
    if (offered || !tools || typeof tools.registerTool !== 'function') return;
    offered = true;
    const response = await fetch(ABOUT, { headers: { Accept: 'application/json' } });
    const about = await response.json();
    if (!response.ok || about.execution.effect !== 'read') return;
    const words = {
      title: about.title,
      description: about.description,
      inputSchema: about.input.schema,
      outputSchema: about.output.schema,
      annotations: { readOnlyHint: true, untrustedContentHint: true },
    };
    await tools.registerTool({
      name: about.exposure.mcp.tool,
      ...words, // where Chrome 159 reads them
      naturalLanguageProperties: words, // where the specification puts them
      execute: (input) => read(input || {}),
    });
  }

  // ------------------------------------------------------------------ the element

  class Widget extends HTMLElement {
    connectedCallback() {
      // a published snapshot has no server behind it: the drawing the page came with stands
      if (this.started || 'snapshot' in document.body.dataset) return;
      this.started = true;
      this.style.display = 'block';
      if (this.dataset.host === 'mcp') this.style.padding = '1rem'; // a frame has an edge
      this.transport = this.dataset.host === 'mcp' ? hostTransport(this) : browserTransport(this);
      this.begin();
    }

    disconnectedCallback() {
      this.stop();
    }

    async begin() {
      this.subject = this.dataset.subject;
      this.wire();
      try {
        // the call that opened a host's frame says which widget, narrowed to what
        const opened = await this.transport.ready();
        if (opened) {
          this.dataset.widget = opened.widget.id;
          this.subject = opened.view.subject || undefined;
        }
        if (!this.part('view')) await this.reread();
      } catch (e) {
        this.fail(e);
      }
      if (!this.started) return;
      this.unfollow = this.transport.follow(() => this.soon(), (name) => this.say(name));
      if (this.dataset.host !== 'mcp') {
        // an agent that cannot be offered the reading changes nothing for the person here
        offer((input) => this.transport.read(input)).catch(() => {});
      }
    }

    stop() {
      this.started = false;
      clearTimeout(this.timer);
      if (this.unfollow) this.unfollow();
      this.unfollow = null;
    }

    part(name) {
      return this.querySelector(`[data-part="${name}"]`);
    }

    say(name) {
      this.dataset.state = name;
      const line = this.part('state');
      if (line) line.textContent = SAID[name] || name;
    }

    fail(error) {
      this.dataset.state = 'failed';
      const line = this.part('state');
      const text = `Could not be read: ${error.message}`;
      if (line) line.textContent = text;
      else this.textContent = text;
    }

    soon() {
      clearTimeout(this.timer);
      this.timer = setTimeout(() => this.refresh(), SETTLE_MS);
    }

    async refresh() {
      const was = this.dataset.state;
      try {
        await this.reread();
        // a read that succeeds after one that failed says again how the widget is fed
        if (was === 'failed') this.say(this.dataset.host === 'mcp' ? 'polling' : 'live');
      } catch (e) {
        this.fail(e);
      }
    }

    async reread() {
      // only the newest question's answer is shown: an older one may arrive after it
      this.asked = (this.asked || 0) + 1;
      const mine = this.asked;
      const input = { draw: true };
      if (this.dataset.widget) input.widget = this.dataset.widget;
      if (this.subject) input.subject = this.subject;
      const answer = await this.transport.read(input);
      if (mine === this.asked) this.swap(answer);
    }

    /** Put the parts of a newer drawing in the place of the ones that differ. */
    swap(answer) {
      if (answer.revision === this.dataset.revision) return;
      this.dataset.revision = answer.revision;
      // the server's own drawing, every text in it escaped there (`cockpit::html`)
      const holder = document.createElement('template');
      holder.innerHTML = answer.html;
      const view = this.part('view');
      if (!view) {
        this.replaceChildren(holder.content);
      } else {
        const newer = holder.content.querySelector('[data-part="view"]');
        for (const box of newer.querySelectorAll('[data-section]')) {
          const open = view.querySelector(`[data-section="${box.dataset.section}"]`);
          if (open) box.open = open.open; // as the reader left it
        }
        view.replaceWith(newer);
        // the form stays while the subject does, with whatever is being written in it
        const controls = holder.content.querySelector('[data-part="controls"]');
        if (controls.dataset.subject !== this.part('controls').dataset.subject) {
          this.part('controls').replaceWith(controls);
        }
      }
      this.wire();
      this.transport.resized();
    }

    /** Give the drawing's controls their behaviour, each once. */
    wire() {
      for (const box of this.querySelectorAll('[data-section]')) {
        box.addEventListener('toggle', () => this.transport.resized());
      }
      const select = this.querySelector('select[data-subjects]');
      if (select && !select.wired) {
        select.wired = true;
        select.addEventListener('change', () => {
          this.subject = select.value;
          this.transport.chosen(this.subject);
          this.refresh();
        });
      }
      for (const form of this.querySelectorAll('form[data-call]')) {
        if (!form.wired) {
          form.wired = true;
          this.wireForm(form);
        }
      }
    }

    wireForm(form) {
      const action = JSON.parse(form.dataset.call);
      const button = form.querySelector('button[type="submit"]');
      const said = form.querySelector('[data-said]');
      let retry = token();
      button.disabled = false;
      // the button's click and not the form's submit: a host's frame need not allow forms, and
      // there a submit never fires. Enter in a field clicks the button too.
      button.addEventListener('click', async (event) => {
        event.preventDefault();
        if (!form.reportValidity()) return;
        const input = { ...action.input };
        for (const [name, value] of new FormData(form)) input[name] = value.trim();
        if (action.identity && this.transport.identity) input[action.identity] = this.transport.identity;
        // the key changes only once the call succeeded, so a repeated submit writes once
        if (action.retry_key) input[action.retry_key] = retry;
        button.disabled = true;
        said.textContent = 'Sending';
        try {
          await this.transport.call(action, input);
          retry = token();
          form.reset();
          said.textContent = 'Recorded.';
          await this.refresh();
        } catch (e) {
          said.textContent = `Not done: ${e.message}`;
        } finally {
          button.disabled = false;
        }
      });
    }
  }

  if (!window.customElements.get('mj-widget')) window.customElements.define('mj-widget', Widget);
})();
