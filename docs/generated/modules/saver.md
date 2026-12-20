<!-- GENERATED FILE — DO NOT EDIT DIRECTLY
     Source: the `saver` module of the canonical Majordomus capability registry; regenerate with `majordomus generate`
     Generator: majordomus-cli 1.6.0 -->
# Module `saver` — The saver

Generated ASCII art that draws only what the capabilities answered (docs/SAVER.md): a Rhai derivation (share/saver/derive.rhai) infers strands, bands, a wave, a mood and a tempo from dashboard.overview, any named capability and the bus, and the scenes — scripted capabilities that implement `saver.scene/v1`, shipped under share/capabilities or added by a repository under .ai/repo/capabilities — draw them, every colour the source's verdict and unknown never green. It stores nothing; `majordomus saver` animates it in a terminal and `/ui/saver` in a browser.

Stability: experimental. Capabilities: 2.

## `saver.frame` — One frame of the saver

One still of a saver scene (a capability that implements `saver.scene/v1`) over `saver.model`, framed with the scene's caption, the mood, the bus's ticker and every source's provenance: as plain text and as rows of coloured runs (`#rrggbb`). The same seed and seconds over the same model are the same scene. The model is read at most every 20 seconds, and the provenance says when. Reads only.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_saver_frame` |
| HTTP | `GET /api/v1/saver/frame` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::saver |
| tags | saver, art, dashboard, observability |

| input | type | required | description |
|---|---|---|---|
| `scene` | string or null | no | The scene, by its name without `saver-scene.` (default the first). An unknown one is
refused, naming the ones there are. |
| `width` | integer or null | no | Columns (default 120, kept within 40..320). |
| `height` | integer or null | no | Rows (default 36, kept within 12..120). |
| `set` | string or null | no | Settings of the scenes, comma-separated: `rain.density=1.5`. |
| `seed` | integer or null | no | Where marks are placed: the same seed and seconds over the same model are the same scene. |
| `seconds` | number or null | no | Seconds of the scene's own time run before the still is taken (default 5, at most 20). |
| `sources` | string or null | no | As `saver.model`'s. |
| `bus` | boolean or null | no | As `saver.model`'s. |

Output: `SaverStill`.

## `saver.model` — What the saver draws

The model the saver's Rhai derivation inferred from dashboard.overview, the capabilities named in `sources` and the bus (monitor.stream, the last hour): strands of text with their source's verdict and JSON pointer, bands of numbers, a wave, the bus's newest signals, a mood (the worst verdict word), a tempo, and one provenance line per source saying when it was read or why it could not be. Read anew for every call. Reads only.

| | |
|---|---|
| kind | query |
| stability | experimental |
| MCP tool | `majordomus_saver_model` |
| HTTP | `GET /api/v1/saver/model` |
| cache | — |
| benchmark | required |
| provenance | builtin majordomus_cli::capability::builtin::saver |
| tags | saver, art, dashboard, observability |

| input | type | required | description |
|---|---|---|---|
| `sources` | string or null | no | Further capabilities to read besides `dashboard.overview`, comma-separated, each asked
with an empty input. A `saver.` capability is refused: the saver does not draw itself. |
| `bus` | boolean or null | no | Whether the bus (`monitor.stream`, the last hour) is read; default true. |

Output: `SaverModel`.

