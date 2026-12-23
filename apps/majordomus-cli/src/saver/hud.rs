//! The frame around a scene: a header that names the scene, the mood and the time, a
//! caption that says what the marks are, a footer that runs the bus's ticker, and a panel
//! with where every source was read. The art is free; the frame keeps it honest.

use std::sync::OnceLock;

use super::canvas::{designed, Canvas, Rgb};
use super::model::{Model, Verdict};

/// The neutral ink of the frame and the graticule, which no verdict has: the design's body
/// text in the dark theme. Read once.
pub(crate) fn ink() -> Rgb {
    static INK: OnceLock<Rgb> = OnceLock::new();
    *INK.get_or_init(|| designed(|d| d.resolve("body", true).map(|r| r.literal)))
}

/// Rows the frame takes from the screen: a header and two of caption above, a
/// footer below.
pub(crate) const ROWS: usize = 4;

/// What the frame needs besides the model.
pub(crate) struct Frame<'a> {
    /// The scene's name.
    pub(crate) scene: &'a str,
    /// Its position and the count, for `[2/4]`.
    pub(crate) index: (usize, usize),
    /// What the scene's marks are.
    pub(crate) caption: String,
    /// Seconds since the Unix epoch, for the clock.
    pub(crate) now: f64,
    /// Seconds the ticker has run.
    pub(crate) scroll: f64,
    /// Whether the provenance panel is shown.
    pub(crate) panel: bool,
    /// Whether the motion is paused.
    pub(crate) paused: bool,
    /// The keys, for the footer; empty when nothing reads keys (`--once`).
    pub(crate) keys: &'a str,
}

/// The whole screen: the frame drawn around `scene`, which is `ROWS` rows shorter.
pub(crate) fn compose(w: usize, h: usize, scene: &Canvas, model: &Model, f: &Frame) -> Canvas {
    let mut out = Canvas::new(w, h);
    for (x, y, c) in scene.lit_cells() {
        out.put(x, y + ROWS - 1, c.ch, c.hue, c.lum);
    }
    if h < ROWS + 1 {
        return out;
    }
    header(&mut out, model, f);
    for (i, line) in wrapped(&f.caption, w.saturating_sub(2)).iter().enumerate() {
        blank(&mut out, i + 1);
        out.text(1, i + 1, line, ink(), 0.55);
    }
    footer(&mut out, model, f);
    if f.panel {
        panel(&mut out, model);
    }
    out
}

/// `text` on two lines of at most `room` characters, broken between words; what does not fit is
/// marked as missing.
fn wrapped(text: &str, room: usize) -> [String; 2] {
    let mut lines = [String::new(), String::new()];
    let mut at = 0;
    for word in text.split_whitespace() {
        let fits = |l: &String| l.chars().count() + 1 + word.chars().count() <= room;
        if at == 0 && !lines[0].is_empty() && !fits(&lines[0]) {
            at = 1;
        }
        if at == 1 && !lines[1].is_empty() && !fits(&lines[1]) {
            while !lines[1].is_empty() && lines[1].chars().count() + 4 > room {
                lines[1].pop();
            }
            lines[1].push_str(" ...");
            break;
        }
        if !lines[at].is_empty() {
            lines[at].push(' ');
        }
        lines[at].push_str(word);
    }
    lines
}

fn blank(out: &mut Canvas, y: usize) {
    for x in 0..out.w {
        out.put(x, y, ' ', ink(), 0.0);
    }
}

fn clock(now: f64) -> String {
    let day = now as u64 % 86_400;
    format!("{:02}:{:02}:{:02}Z", day / 3600, day % 3600 / 60, day % 60)
}

fn header(out: &mut Canvas, model: &Model, f: &Frame) {
    blank(out, 0);
    let mut x = 1;
    let mut put = |out: &mut Canvas, text: &str, hue: Rgb, lum: f32| {
        out.text(x, 0, text, hue, lum);
        x += text.chars().count();
    };
    put(out, "majordomus", ink(), 1.0);
    put(out, "::", ink(), 0.45);
    put(out, "saver", Verdict::Signal.colour(), 1.0);
    put(out, "  ", ink(), 0.0);
    put(
        out,
        &format!("[{}/{}] {}", f.index.0 + 1, f.index.1, f.scene),
        ink(),
        0.85,
    );
    put(out, "  mood ", ink(), 0.45);
    put(out, model.mood.word(), model.mood.colour(), 1.0);
    put(out, &format!("  tempo {:.2}x", model.tempo), ink(), 0.6);
    if f.paused {
        put(out, "  PAUSED", Verdict::Warn.colour(), 1.0);
    }
    let right = clock(f.now);
    let at = out.w.saturating_sub(right.len() + 1);
    out.text(at, 0, &right, ink(), 0.85);
}

fn footer(out: &mut Canvas, model: &Model, f: &Frame) {
    let y = out.h - 1;
    blank(out, y);
    let keys = f.keys;
    let room = out.w.saturating_sub(keys.len() + 3);
    // the news, then where everything was read: a screen without its panel still says it
    let lines: Vec<_> = model.ticker.iter().chain(&model.provenance).collect();
    // the ticker scrolls one cell every 0.12 s across everything it holds
    let mut x = 1usize;
    let total: usize = lines.iter().map(|l| l.text.chars().count() + 5).sum();
    if total > 0 {
        let shift = (f.scroll / 0.12) as usize % total.max(1);
        let mut cells: Vec<(char, Rgb)> = Vec::with_capacity(total);
        for l in &lines {
            cells.extend(l.text.chars().map(|c| (c, l.verdict.colour())));
            cells.extend("  |  ".chars().map(|c| (c, ink())));
        }
        let scroll = total > room;
        for i in 0..room.min(total) {
            let (ch, hue) = cells[if scroll { (i + shift) % total } else { i }];
            out.put(x, y, ch, hue, 0.8);
            x += 1;
        }
    }
    if !keys.is_empty() {
        out.text(out.w.saturating_sub(keys.len() + 1), y, keys, ink(), 0.5);
    }
}

fn panel(out: &mut Canvas, model: &Model) {
    let mut lines: Vec<(String, Rgb)> = model
        .provenance
        .iter()
        .map(|l| {
            (
                format!(" {} {}", mark(l.verdict), l.text),
                l.verdict.colour(),
            )
        })
        .collect();
    let shares = model.shares();
    let legend: Vec<String> = Verdict::ALL
        .iter()
        .zip(shares)
        .map(|(v, s)| format!("{} {:.0}%", v.word(), s * 100.0))
        .collect();
    lines.push((
        format!(" {} strands: {}", model.strands.len(), legend.join(" ")),
        ink(),
    ));
    let inner = lines
        .iter()
        .map(|(t, _)| t.chars().count())
        .max()
        .unwrap_or(0)
        + 1;
    let width = (inner + 2).min(out.w.saturating_sub(2));
    let height = lines.len() + 2;
    if out.h < height + ROWS + 2 || width < 20 {
        return;
    }
    let (x0, y0) = (1, out.h - 1 - height);
    for y in y0..y0 + height {
        for x in x0..x0 + width {
            let edge_y = y == y0 || y == y0 + height - 1;
            let edge_x = x == x0 || x == x0 + width - 1;
            let ch = match (edge_x, edge_y) {
                (true, true) => '+',
                (false, true) => '-',
                (true, false) => '|',
                _ => ' ',
            };
            out.put(x, y, ch, ink(), if ch == ' ' { 0.0 } else { 0.4 });
        }
    }
    out.text(x0 + 2, y0, " sources ", ink(), 0.8);
    for (i, (text, hue)) in lines.iter().enumerate() {
        let text: String = text.chars().take(width - 2).collect();
        out.text(x0 + 1, y0 + 1 + i, &text, *hue, 0.85);
    }
}

fn mark(v: Verdict) -> char {
    match v {
        Verdict::Ok => '*',
        Verdict::Warn => '!',
        Verdict::Fail => 'x',
        Verdict::Unknown => '?',
        Verdict::Signal => '~',
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::saver::model::Line;

    #[test]
    fn a_caption_breaks_between_words_and_says_when_it_is_cut() {
        assert_eq!(wrapped("a bc d", 4), ["a bc", "d"]);
        let cut = wrapped("one two three four five six", 9);
        assert_eq!(cut[0], "one two");
        assert!(
            cut[1].ends_with(" ...") && cut[1].chars().count() <= 9,
            "{cut:?}"
        );
    }

    #[test]
    fn the_frame_names_the_scene_the_mood_and_every_source() {
        let model = Model {
            mood: Verdict::Fail,
            provenance: vec![Line {
                text: "dashboard.overview read 11:14:03 in 13100ms".into(),
                verdict: Verdict::Ok,
            }],
            ..Model::default()
        };
        let f = Frame {
            scene: "rain",
            index: (0, 4),
            caption: "rain: test".into(),
            now: 3661.0,
            scroll: 0.0,
            panel: true,
            paused: false,
            keys: "q quit",
        };
        let screen = compose(100, 20, &Canvas::new(100, 16), &model, &f).plain();
        let first = screen.lines().next().unwrap();
        assert!(first.contains("majordomus::saver") && first.contains("[1/4] rain"));
        assert!(first.contains("mood fail") && first.ends_with("01:01:01Z"));
        assert!(screen.contains("rain: test"));
        assert!(screen.contains("* dashboard.overview read 11:14:03"));
        assert!(screen.lines().last().unwrap().ends_with("q quit"));
    }

    fn frame(panel: bool) -> Frame<'static> {
        Frame {
            scene: "rain",
            index: (0, 4),
            caption: "rain: test".into(),
            now: 0.0,
            scroll: 0.0,
            panel,
            paused: false,
            keys: "",
        }
    }

    /// A screen too short for the frame shows the scene alone, with no header a row would cut.
    #[test]
    fn a_screen_shorter_than_the_frame_shows_only_the_scene() {
        let mut scene = Canvas::new(30, 1);
        scene.put(0, 0, '*', ink(), 1.0);
        let screen = compose(30, ROWS, &scene, &Model::sample(6), &frame(true)).plain();
        assert!(!screen.contains("majordomus"), "{screen}");
        assert_eq!(screen.lines().nth(ROWS - 1).map(str::trim_end), Some("*"));
    }

    /// A panel that would not fit is left out, and the frame around it is still drawn.
    #[test]
    fn a_panel_that_does_not_fit_is_left_out() {
        let screen = compose(
            100,
            6,
            &Canvas::new(100, 2),
            &Model::sample(6),
            &frame(true),
        )
        .plain();
        assert!(screen.contains("majordomus::saver"), "{screen}");
        assert!(!screen.contains(" sources "), "{screen}");
    }

    /// Every verdict has its own mark in the panel, so it is told apart without its colour.
    #[test]
    fn every_verdict_has_its_own_mark() {
        let marks: Vec<char> = Verdict::ALL.iter().map(|v| mark(*v)).collect();
        assert_eq!(marks, ['*', '!', 'x', '?', '~']);
    }
}
