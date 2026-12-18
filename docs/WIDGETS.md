# Widgets

A widget is a live view of capabilities that already exist. The UI shows it at `/ui/widgets`,
and an MCP Apps host such as Claude shows the same drawing inside a conversation.

A widget holds no fact of its own and carries out no action of its own. It names the
capabilities it reads and the ones it offers.

```mermaid
flowchart LR
  caps["existing capabilities"] --> read["widgets.read"]
  files["share/widgets/ID.yaml and ID.rhai"] --> read
  read --> draw["one server drawing"]
  draw --> ui["/ui/widgets"]
  draw --> host["MCP Apps host"]
  ui -- "action" --> caps
  host -- "action" --> caps
```

## Use one

1. Start the server of the checkout: `majordomus serve ensure`.
2. Open `/ui/widgets` at the address it prints. One widget has a page of its own, for example
   `/ui/widgets/intent.control`.
3. In an MCP Apps host, connect the server's `/mcp` and ask for the tool `majordomus_widget`.

The same state as data is `GET /api/v1/widgets/read?widget=intent.control`. `draw=true` adds the
drawing. `GET /api/v1/widgets` lists every widget, and every declaration that could not be read.

## Add one

Add two files to `share/widgets/`. Nothing else is registered.

- `<id>.yaml` names the title, the icon, the `sources` and the `actions`.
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

| Host | Shows live state | Carries an action | Seen on |
| --- | --- | --- | --- |

## What it does not do yet

- An MCP host is asked again every 20 seconds. The live channel reaches browsers only.
- A widget cannot place another widget inside itself.
