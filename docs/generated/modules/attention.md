<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `attention` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.5.1 -->
# Module `attention` — attention

Capabilities of the 'attention' namespace, each a definition and a script in files (docs/SCRIPTED_CAPABILITIES.md).

## `attention.list` — What needs attention

Every item of the dashboard that is not fine, the worst first, with where it was read. A source that could not answer is listed as unknown, never left out. Reads only.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_attention_list` |
| HTTP | `GET /api/v1/attention/list` |
| cache | — |
| benchmark | required |
| provenance | share/capabilities/attention.list.yaml |
| tags | dashboard, attention, scripted |

| input | type | required | description |
|---|---|---|---|
| `most` | integer | no | The most items listed. |

Output: `attention.list.output`.

