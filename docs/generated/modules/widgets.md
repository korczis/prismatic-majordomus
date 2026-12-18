<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `widgets` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.5.1 -->
# Module `widgets` — Widgets

Declared live views of other capabilities, drawn once, for the UI and for every MCP Apps host.

Stability: experimental. Capabilities: 2.

## `widgets.list` — Every widget there is

Every widget the distribution declares, discovered from its files: what it answers, the capabilities it reads and offers, where the UI shows it and the MCP Apps resource that draws it; and every declaration that could not be read, with the reason.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_widgets` |
| HTTP | `GET /api/v1/widgets` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::widgets |
| tags | widgets, introspection |

Input: none.

Output: `WidgetList`.

## `widgets.read` — Show one widget

Show one live widget: `intent.control` (an intent, its criteria, milestones and observations), `mesh.status` (machines, runtimes and workers) or any other `widgets.list` names. An MCP Apps host draws it as an interactive view; any other client reads the same view as data and as text. Its actions are other capabilities, called by their own names.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_widget` |
| HTTP | `GET /api/v1/widgets/read` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::widgets |
| tags | widgets |

| input | type | required | description |
|---|---|---|---|
| `widget` | string or null | no | The widget's id, as `widgets.list` names it. Absent: `intent.control`. |
| `subject` | string or null | no | What to narrow it to: the id of one of the `choices` it answered. |
| `draw` | boolean | no | Whether the answer also carries the widget drawn as HTML, which is what a host that
shows it asks for. Absent: no. |

Output: `WidgetView`.

