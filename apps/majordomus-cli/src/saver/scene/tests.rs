use super::*;
use crate::capability::scripted;
use crate::saver::testing::scenes;

fn director(name: &str, model: &Model, size: (usize, usize)) -> Director {
    let all = configured(&scenes(), &[]).expect("the settings");
    let mut d = Director::new(&all, Some(name), 0.0, size, 7).expect("a director");
    d.model(model);
    d
}

#[test]
fn every_shipped_scene_holds_and_draws_every_fixture() {
    let all = scenes();
    assert!(all.len() >= 4, "{}", all.len());
    for s in &all {
        for (model, size) in [
            (Model::waiting("reading"), (40, 9)),
            (Model::sample(6), (80, 21)),
            (Model::sample(512), (320, 116)),
        ] {
            let mut d = director(s.name(), &model, size);
            d.step(4.0);
            let text = d.draw().plain();
            assert!(
                !text.contains("cannot be drawn"),
                "{} {size:?}:\n{text}",
                s.name()
            );
            assert!(
                !text.trim().is_empty() || model.bands.is_empty(),
                "{}",
                s.name()
            );
        }
    }
}

#[test]
fn the_same_seed_phase_and_model_are_the_same_frame_whatever_was_drawn_before() {
    for s in scenes() {
        let model = Model::sample(40);
        let mut once = director(s.name(), &model, (100, 30));
        once.step(8.0);
        let mut often = director(s.name(), &model, (100, 30));
        for _ in 0..8 {
            often.draw();
            often.step(1.0);
        }
        assert_eq!(once.draw().plain(), often.draw().plain(), "{}", s.name());
    }
}

#[test]
fn a_lit_cell_has_a_colour_of_the_model_or_the_neutral_ink() {
    let model = Model::sample(40);
    let mut hues: Vec<_> = model.strands.iter().map(|s| s.verdict.colour()).collect();
    hues.extend(model.bands.iter().map(|b| b.verdict.colour()));
    hues.extend([model.mood.colour(), ink()]);
    for s in scenes() {
        let mut d = director(s.name(), &model, (100, 30));
        d.step(5.0);
        for (x, y, c) in d.draw().lit_cells() {
            assert!(hues.contains(&c.hue), "{} {x},{y}: {:?}", s.name(), c.hue);
        }
    }
}

#[test]
fn an_unknown_scene_is_refused_naming_the_ones_there_are() {
    let all = configured(&scenes(), &[]).expect("the settings");
    let e = Director::new(&all, Some("tunnel"), 0.0, (80, 20), 1)
        .err()
        .expect("refused");
    assert!(e.contains("tunnel") && e.contains("rain"), "{e}");
}

#[test]
fn a_setting_is_judged_by_its_own_schema() {
    let all = scenes();
    let set = |text: &str| configured(&all, &[text.to_string()]);
    let rain = set("rain.density=1.5").expect("admitted");
    let (_, config) = rain.iter().find(|(s, _)| s.name() == "rain").expect("rain");
    assert_eq!(config["density"], serde_json::json!(1.5));
    for wrong in [
        "rain.density=99",
        "rain.density=x",
        "rain.colour=1",
        "tunnel.x=1",
        "density=1",
    ] {
        assert!(set(wrong).is_err(), "{wrong}");
    }
}

fn paint(marks: Value) -> Result<Canvas, String> {
    let marks: Vec<Mark> = serde_json::from_value(marks).map_err(|e| e.to_string())?;
    let mut out = Canvas::new(80, 20);
    marks::paint(&marks, &Model::sample(6), &mut out).map(|()| out)
}

#[test]
fn a_mark_cannot_claim_what_the_model_does_not_hold() {
    let json = |text: &str| serde_json::from_str::<Value>(text).expect("json");
    for wrong in [
        r#"[{"mark":"drop","of":"strand:99","x":1,"y":4,"tail":3}]"#,
        r#"[{"mark":"glyph","x":1,"y":1,"ink":"A"}]"#,
        r#"[{"mark":"glyph","x":1,"y":1,"ink":"*","hue":"green"}]"#,
        r#"[{"mark":"word","of":"nothing","x":1,"y":1}]"#,
        r#"[{"mark":"field","waves":[]}]"#,
        r#"[{"mark":"line","x1":0,"y1":0,"x2":100000,"y2":0,"ink":"-"}]"#,
    ] {
        assert!(paint(json(wrong)).is_err(), "{wrong}");
    }
    let off = r#"[{"mark":"glyph","x":-5,"y":900,"ink":"*"}]"#;
    assert_eq!(
        paint(json(off))
            .expect("off the screen is no error")
            .lit_cells()
            .count(),
        0
    );
}

#[test]
fn marks_that_cover_the_screen_too_often_are_stopped() {
    let bar = serde_json::json!({ "mark": "bar", "of": "band:0", "x": 0, "width": 80, "level": 1 });
    let e = paint(Value::Array(vec![bar; 200])).expect_err("stopped");
    assert!(e.contains("more often"), "{e}");
}

#[test]
fn a_fields_colours_cover_the_shares_of_their_verdicts() {
    let model = Model::sample(40);
    let mut d = director("plasma", &model, (160, 40));
    d.step(3.0);
    let canvas = d.draw();
    for (verdict, share) in Verdict::ALL.iter().zip(model.shares()) {
        let hue = verdict.colour();
        let cells = canvas.lit_cells().filter(|(_, _, c)| c.hue == hue).count();
        let part = cells as f32 / (160.0 * 40.0);
        assert!(
            (part - share).abs() < 0.02,
            "{verdict:?}: {part} for {share}"
        );
    }
}

#[test]
fn news_falls_and_what_the_bus_already_held_does_not() {
    use crate::saver::model::Line;
    let line = |text: &str| Line {
        text: text.into(),
        verdict: Verdict::Signal,
    };
    let mut model = Model {
        ticker: vec![line("old")],
        ..Model::sample(6)
    };
    let mut seen = Seen::default();
    seen.model(&model, 1.0);
    assert!(View::of(&model, &seen, 1.0).signals.is_empty());
    model.ticker.insert(0, line("new"));
    seen.model(&model, 5.0);
    let signals = View::of(&model, &seen, 6.0).signals;
    assert_eq!(signals.len(), 1);
    assert_eq!(
        (signals[0].of.as_str(), signals[0].since),
        ("signal:0", 5.0)
    );
    assert!(
        seen.ageing(40.0) && !seen.ageing(40.0),
        "news grows old once"
    );
}

#[test]
fn the_deck_is_dealt_by_weight() {
    let model = Model::sample(40);
    let view = View::of(&model, &Seen::default(), 0.0);
    let total: f32 = model.strands.iter().map(|s| s.weight).sum();
    for (i, s) in model.strands.iter().enumerate() {
        let of = format!("strand:{i}");
        let dealt = view.deck.iter().filter(|c| c.of == of).count() as f32;
        let fair = s.weight / total * view.deck.len() as f32;
        assert!((dealt - fair).abs() <= 1.0, "{of}: {dealt} for {fair}");
    }
}

#[test]
fn a_turn_during_a_fade_goes_on_from_the_scene_coming_in() {
    let all = configured(&scenes(), &[]).expect("the settings");
    let mut d = Director::new(&all, None, 0.0, (80, 20), 1).expect("a director");
    d.turn(1);
    d.step(0.5);
    d.turn(1);
    assert_eq!((d.current, d.next.map(|(i, _)| i)), (1, Some(2)));
}

/// A scene nobody compiled: two files in a repository, and it is drawn.
#[test]
fn a_scene_dropped_into_a_repository_is_a_scene() {
    let dir = tempfile::tempdir().expect("a directory");
    let own = dir.path().join(scripted::REPOSITORY);
    std::fs::create_dir_all(&own).expect("created");
    let yaml = "schema: capability/v1\nid: saver-scene.dot\ntitle: Dot\ndescription: One mark\nimplements: saver.scene/v1\n";
    std::fs::write(own.join("dot.yaml"), yaml).expect("written");
    let body = r#"fn draw(m, c, f) { [#{ mark: "glyph", of: "mood", x: 3, y: 2, ink: "*" }] }"#;
    std::fs::write(own.join("dot.rhai"), body).expect("written");
    let builtin = crate::capability::builtin::all();
    let loaded = scripted::load(
        None,
        dir.path(),
        builtin.iter().map(|e| &e.capability),
        true,
    );
    assert!(loaded.diagnostics.is_empty(), "{:?}", loaded.diagnostics);
    let all = configured(&loaded.scripted, &[]).expect("the settings");
    let mut d = Director::new(&all, Some("dot"), 0.0, (10, 5), 1).expect("a director");
    d.model(&Model::sample(6));
    let lit: Vec<_> = d.draw().lit_cells().map(|(x, y, c)| (x, y, c.ch)).collect();
    assert_eq!(lit, [(3, 2, '*')]);
}
