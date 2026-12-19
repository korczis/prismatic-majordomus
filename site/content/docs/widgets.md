+++
title = "Widgets"
description = "widgets: live views of existing capabilities, declared as two files under `share/widgets/` and drawn once by the server for `/ui/widgets` and for an MCP Apps host, what protects them, and where each was seen working"
weight = 55
[extra]
source = "docs/WIDGETS.md"
+++

{% raw %}

A widget is a live view of capabilities that already exist. The UI shows it at `/ui/widgets`,
and an MCP Apps host such as Claude shows the same drawing inside a conversation.

A widget holds no fact of its own and carries out no action of its own. It names the
capabilities it reads and the ones it offers.

<pre class="mermaid">
flowchart LR
  caps["existing capabilities"] --&gt; read["widgets.read"]
  files["share/widgets/ID.yaml and ID.rhai"] --&gt; read
  read --&gt; draw["one server drawing"]
  draw --&gt; ui["/ui/widgets"]
  draw --&gt; host["MCP Apps host"]
  ui -- "action" --&gt; caps
  host -- "action" --&gt; caps
</pre>


## Use one

1. Start the server of the checkout: `majordomus serve ensure`.
2. Open `/ui/widgets` at the address it prints. One widget has a page of its own, for example
   `/ui/widgets/intent.control`. What you choose there stays in the address as `?subject=`.
3. In an MCP Apps host, connect the server's `/mcp` and ask for the tool `majordomus_widget`.

To record an observation about an intent, first use "Say that you work on this". The mesh takes a
record only from a session that holds a live claim on its path, and this makes an advisory one:
it tells the other sessions and keeps nobody out. Without it the widget says why it was refused.

The same state as data is `GET /api/v1/widgets/read?widget=intent.control`. `draw=true` adds the
drawing. `GET /api/v1/widgets` lists every widget, and every declaration that could not be read.

## An agent in the browser

Where the browser has WebMCP, a page with widgets offers its agent one tool, `majordomus_widget`,
which only reads. Its description and its schemas are the registry's. An action is never offered:
it stays a click of the person at the page. A browser without WebMCP is asked for nothing.

WebMCP is a draft. It was tried in Chrome 159 on 2026-12-19 with its feature flag on: the tool was
listed and answered. Without the flag that Chrome has no WebMCP.

## Add one

Add two files to `share/widgets/`. Nothing else is registered, and a running server needs no
restart. The gallery takes a new widget in within about a minute; its own page is there at once.

- `<id>.yaml` names the title, the icon, the `sources` and the `actions`. `{subject}` in an
  action's input is replaced by what is being shown.
- `<id>.rhai` holds `fn project(data, subject)`. `data` has one entry per source. A source that
  did not answer is `()`, so the script can say "not read" and never show a zero instead.

The script answers the fields of `Projection` in `apps/majordomus-cli/src/widgets/mod.rs`. A
field it does not know is refused with its name. A source must be a capability that only reads.

## What protects it

- The script runs in a sandbox: no file, process, network or clock, and bounded work.
- An action goes to the capability's own route or tool, which validates and authorizes it.
- `widgets.read` answers callers of this machine only, because it composes reads that do.
- The server escapes every text of a drawing. The script of the page adds no markup.
- The document an MCP host receives holds no data and no secret, and loads nothing.

## Where it was seen working

A row is added when the widget was seen working in that host, with the date. A host that is not
listed was not tried.

<div class="overflow-x-auto" tabindex="0">

| Host | Shows live state | Carries an action | Seen on |
| --- | --- | --- | --- |
| Headless Chromium, `/ui/widgets` | yes, pushed | yes | 2026-12-18 |

</div>


`test/widget/host.mjs` draws the widget in a stand-in for an MCP Apps host, written from the
specification of 2026-01-26. It passed on 2026-12-18. It is a test of this server and no evidence
about any real host, so it has no row.

To see it again: `test/run.sh 5376_a_widget_is_live_in_a_browser_and_in_a_host`.

## What it does not do yet

- An MCP host is asked again every 20 seconds. The live channel reaches browsers only.
- A widget cannot place another widget inside itself.
{% endraw %}
