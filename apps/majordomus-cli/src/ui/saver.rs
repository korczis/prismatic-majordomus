//! The saver as a screen of the UI (docs/SAVER.md): the same frames `majordomus saver` draws
//! in a terminal, drawn by the server through `saver.frame` and shown as coloured ASCII.
//!
//! The page is whole without JavaScript: the server draws the first frame into it. With
//! JavaScript, `saver.js` asks `saver.frame` for the next one every few seconds, cross-fades
//! the two, and turns to the next scene on its own; nothing is drawn in the browser that the
//! server did not draw. The query picks the first frame: `scene`, `width`, `height`, `seed`,
//! `sources`, `set`.

use serde_json::{json, Map, Value};

use crate::capability::handler::Context;
use crate::cockpit::html::{el, El};
use crate::saver::scene;

use super::shell::View;
use super::source::ask_input;
use super::view::hero;

/// The route.
pub const ROUTE: &str = "/ui/saver";

/// The script that animates the screen, under the UI's assets.
pub const LIB: &str = "saver.js";

/// The query keys handed to `saver.frame`, and whether each is a number.
const KEYS: &[(&str, bool)] = &[
    ("scene", false),
    ("width", true),
    ("height", true),
    ("seed", true),
    ("sources", false),
    ("set", false),
];

/// The input of the first frame, read from the query.
fn input(query: &[(String, String)]) -> Value {
    let mut map = Map::new();
    for (key, numeric) in KEYS {
        if let Some((_, v)) = query.iter().find(|(k, _)| k == key) {
            let value = match numeric {
                true => v.parse::<u64>().map(Value::from).unwrap_or(Value::Null),
                false => Value::from(v.clone()),
            };
            if !value.is_null() {
                map.insert((*key).to_string(), value);
            }
        }
    }
    map.entry("width").or_insert(json!(140));
    map.entry("height").or_insert(json!(40));
    Value::Object(map)
}

/// How a frame looks: the ink is the frame's, the stage is dark whatever the theme, because
/// the colours are luminance on black, so its ground and its text are the design's sunken
/// ground and muted text in the dark theme. Inline, so the screen needs no stylesheet build.
fn style() -> String {
    let dark = |role: &str| {
        let design = crate::design::DesignSystem::compiled().ok();
        design
            .and_then(|d| d.resolve(role, true))
            .map(|r| r.literal)
            .unwrap_or_default()
    };
    format!(
        "background:{};color:{};font:12px/1.12 ui-monospace,SFMono-Regular,Menlo,monospace;padding:14px;margin:0;border-radius:10px;overflow:hidden;white-space:pre;transition:opacity 900ms ease",
        dark("sunken"),
        dark("muted")
    )
}

/// A frame's rows as a `<pre>` of coloured spans.
pub fn pre(frame: &Value) -> El {
    let mut pre = el("pre")
        .attr("data-saver-frame", "")
        .attr("aria-hidden", "true")
        .attr("style", style());
    for row in frame["rows"].as_array().into_iter().flatten() {
        for run in row.as_array().into_iter().flatten() {
            let text = run["text"].as_str().unwrap_or_default();
            pre = match run["colour"].as_str().filter(|c| !c.is_empty()) {
                Some(colour) => pre.child(
                    el("span")
                        .attr("style", format!("color:{colour}"))
                        .text(text),
                ),
                None => pre.child(el("span").text(text)),
            };
        }
        pre = pre.child(el("span").text("\n"));
    }
    pre
}

/// The names of the scenes `capabilities.contracts` answers for the scene contract; `None`
/// when it did not answer, which is drawn as unknown and never as no scenes.
fn scene_names(contracts: &Value) -> Option<Vec<&str>> {
    let contract = contracts["contracts"]
        .as_array()?
        .iter()
        .find(|c| c["id"] == scene::CONTRACT)?;
    let members = contract["members"].as_array()?.iter();
    members
        .map(|m| {
            let id = m.as_str()?;
            Some(id.split_once('.').map_or(id, |(_, name)| name))
        })
        .collect()
}

/// The holder of the moving frames: the frames' own stage, where a new frame is laid over the
/// one it replaces while they cross-fade, and below it the caption and the frame as text. The
/// caption stays out of the stage, so a frame fading in over the stage never covers it: on
/// 2026-12-23 a fading frame laid over the whole holder put the caption's muted text on the
/// stage's dark ground, and the UI audit measured it below contrast at 320 pixels.
fn holder(frame: &Value, lib: &str, asked: &Value, scenes: &str) -> El {
    el("div")
        .attr("data-saver", "")
        .attr("data-saver-lib", lib)
        .attr("data-saver-input", asked.to_string())
        .attr("data-saver-scenes", scenes)
        .child(
            el("div")
                .attr("style", "position:relative")
                .attr("data-saver-stage", "")
                .child(pre(frame)),
        )
        .child(
            el("p")
                .class("mj-ui-dim")
                .attr("data-saver-caption", "")
                .text(frame["caption"].as_str().unwrap_or_default()),
        )
        .child(
            el("pre")
                .attr("data-saver-text", "")
                .attr("hidden", "")
                .text(frame["text"].as_str().unwrap_or_default()),
        )
}

/// The screen.
pub fn screen(ctx: &Context, query: &[(String, String)], lib: &str) -> View {
    let asked = input(query);
    // readings, as every screen's: a request waits for no handler it can do without (I2486)
    let drawn = ask_input(ctx, "saver.frame", asked.clone());
    let contracts = ask_input(ctx, "capabilities.contracts", json!({}));
    let names = contracts.ok().and_then(scene_names).map(|n| n.join(","));
    let stage = match &drawn.value {
        Ok(frame) => holder(frame, lib, &asked, names.as_deref().unwrap_or_default()),
        Err(e) => el("p")
            .class("mj-ui-dim")
            .text(format!("saver.frame could not draw here: {e}")),
    };
    let scenes = el("p").class("mj-ui-dim").text(format!(
        "Scenes: {}. The motion and the shapes are decoration; every letter, number and colour is read out of a capability's answer, and unknown is grey, never green. `majordomus saver` draws the same frames in a terminal; the API is /api/v1/saver/frame and /api/v1/saver/model.",
        names.map_or("unknown".to_string(), |n| n.replace(',', ", "))
    ));
    View::new(
        "Saver",
        el("div")
            .class("mj-ui-stack")
            .child(hero(
                "sparkles",
                "cyan",
                "Saver",
                "Generated ASCII art that draws only what the capabilities answered.",
                "Scenes over the dashboard and the bus, each a script in a file, drawn by the server and cross-faded, with where every mark came from on the frame.",
                vec![],
            ))
            .child(stage)
            .child(scenes),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_query_picks_the_first_frame_and_a_bad_number_is_left_out() {
        let q = |pairs: &[(&str, &str)]| {
            pairs
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            input(&q(&[("scene", "scope"), ("width", "90"), ("seed", "x")])),
            json!({ "scene": "scope", "width": 90, "height": 40 })
        );
    }

    #[test]
    fn the_scenes_are_the_members_the_contract_answers_and_silence_is_unknown() {
        let answer = json!({ "contracts": [
            { "id": "other", "members": ["other.one"] },
            { "id": scene::CONTRACT, "members": ["saver-scene.rain", "bare"] },
        ] });
        assert_eq!(scene_names(&answer), Some(vec!["rain", "bare"]));
        for silent in [
            Value::Null,
            json!({ "contracts": [] }),
            json!({ "contracts": [{ "id": scene::CONTRACT }] }),
            json!({ "contracts": [{ "id": scene::CONTRACT, "members": [7] }] }),
        ] {
            assert_eq!(scene_names(&silent), None, "{silent}");
        }
    }

    /// The caption is drawn below the frames' stage and never inside it, so the frame that
    /// fades in over the stage cannot cover it; the stage holds the frame and nothing else.
    #[test]
    fn the_caption_is_outside_the_stage_a_frame_fades_in_over() {
        let frame = json!({ "rows": [[{ "text": "ab" }]], "caption": "scope", "text": "ab" });
        let html = holder(
            &frame,
            "/ui/saver.js",
            &json!({ "scene": "scope" }),
            "scope,rain",
        )
        .render();
        let stage = html.find("data-saver-stage").expect("a stage");
        let caption = html.find("data-saver-caption").expect("a caption");
        let closed = html[stage..]
            .find("</pre></div>")
            .map(|i| stage + i)
            .expect("the stage closes after its frame");
        assert!(closed < caption, "{html}");
        assert!(html.contains(r#"data-saver-scenes="scope,rain""#), "{html}");
        assert!(html.contains(r#"data-saver-lib="/ui/saver.js""#), "{html}");
        assert_eq!(html.matches("data-saver-frame").count(), 1, "{html}");
    }

    #[test]
    fn a_frame_is_a_pre_of_coloured_spans() {
        let c = crate::saver::model::Verdict::Fail.colour();
        let colour = format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2);
        let frame = json!({ "rows": [[{ "text": "ab", "colour": colour }, { "text": " " }]] });
        let html = pre(&frame).render();
        assert!(
            html.contains(&format!(r#"<span style="color:{colour}">ab</span>"#)),
            "{html}"
        );
        // the stage is the design's, never a colour of its own
        assert!(!html.contains("background:;"), "{html}");
    }
}
