//! The marks a scene places, and the host that paints them.
//!
//! A mark says where, how big and how bright. What it is `of` says the rest: `strand:3`,
//! `band:0`, `signal:1` or `mood` is looked up in the model for its text, its number and its
//! colour. A mark of nothing is decoration: it is drawn in the frame's neutral ink, which no
//! verdict has, and only in punctuation, so it cannot be read as a claim.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use super::super::canvas::{Canvas, Rgb};
use super::super::hud::INK;
use super::super::model::{Model, Verdict};
use super::view::{figure, range};

/// The most marks of one frame.
const MOST: usize = 2048;

/// The most cells one frame writes, per cell of the screen: overlap has a price.
const COATS: usize = 6;

/// One wave of a field.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "SaverSceneWave")]
pub(crate) struct Wave {
    /// Radians a column.
    #[serde(default)]
    x: f64,
    /// Radians a column's width of height; a row is two of them.
    #[serde(default)]
    y: f64,
    /// Radians a column's width away from the centre: a ring.
    #[serde(default)]
    ring: f64,
    /// The centre's column.
    #[serde(default)]
    cx: f64,
    /// The centre's row.
    #[serde(default)]
    cy: f64,
    /// Radians it is ahead.
    #[serde(default)]
    phase: f64,
}

/// One mark. Positions are in cells from the top left and may be fractional.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(tag = "mark", rename_all = "snake_case", deny_unknown_fields)]
#[schemars(rename = "SaverSceneMark")]
pub(crate) enum Mark {
    /// A thing's text spelled down a column, brightest at its head and fading up its tail.
    Drop {
        /// The thing.
        of: String,
        /// The column.
        x: f64,
        /// The head's row.
        y: f64,
        /// Rows the tail takes to fade.
        tail: f64,
    },
    /// A number as a bar standing on the last row but two, its figure above and its label below.
    Bar {
        /// The number.
        of: String,
        /// The first column.
        x: f64,
        /// Columns.
        width: f64,
        /// How much of the height it fills, `[0, 1]`.
        level: f64,
        /// Where its cap floats, `[0, 1]`.
        #[serde(default)]
        cap: f64,
    },
    /// The model's series across the screen, in the mood's colour.
    Trace {
        /// Samples it is scrolled by; nothing joins the newest sample to the oldest.
        #[serde(default)]
        shift: f64,
        /// Where the beam is, `[0, 1]` of the width; behind it the trace fades.
        beam: f64,
        /// How much of the width is lit behind the beam.
        #[serde(default = "one")]
        tail: f64,
    },
    /// The sum of some waves over the whole screen, each verdict colouring its own share of it.
    Field {
        /// The waves; at most eight.
        waves: Vec<Wave>,
    },
    /// One character.
    Glyph {
        /// The thing it is of; decoration when absent.
        #[serde(default)]
        of: Option<String>,
        /// The column.
        x: f64,
        /// The row.
        y: f64,
        /// The character: punctuation.
        ink: char,
        /// How bright, `[0, 1]`.
        #[serde(default = "one")]
        light: f64,
    },
    /// A straight run of one character.
    Line {
        /// The thing it is of; decoration when absent.
        #[serde(default)]
        of: Option<String>,
        /// Where it starts: the column.
        x1: f64,
        /// Where it starts: the row.
        y1: f64,
        /// Where it ends: the column.
        x2: f64,
        /// Where it ends: the row.
        y2: f64,
        /// The character: punctuation.
        ink: char,
        /// How bright, `[0, 1]`.
        #[serde(default = "one")]
        light: f64,
    },
    /// What a thing says, written out: a number with its label, or a text.
    Word {
        /// The thing.
        of: String,
        /// The first column.
        x: f64,
        /// The row.
        y: f64,
        /// How bright, `[0, 1]`.
        #[serde(default = "one")]
        light: f64,
    },
}

fn one() -> f64 {
    1.0
}

/// What a mark is of.
struct Thing {
    hue: Rgb,
    /// Its text, or its label.
    text: String,
    value: Option<f64>,
}

fn thing(model: &Model, of: &str) -> Result<Thing, String> {
    let nothing = || format!("a mark is of {of:?}, and the model has no such thing");
    if of == "mood" {
        return Ok(Thing {
            hue: model.mood.rgb(),
            text: model.mood.word().to_string(),
            value: None,
        });
    }
    let (kind, index) = of.split_once(':').ok_or_else(nothing)?;
    let index: usize = index.parse().map_err(|_| nothing())?;
    let (verdict, text, value) = match kind {
        "strand" => model.strands.get(index).map(|s| (s.verdict, &s.text, None)),
        "signal" => model.ticker.get(index).map(|l| (l.verdict, &l.text, None)),
        "band" => {
            let band = model.bands.get(index);
            band.map(|b| (b.verdict, &b.label, Some(b.value)))
        }
        _ => None,
    }
    .ok_or_else(nothing)?;
    Ok(Thing {
        hue: verdict.rgb(),
        text: text.clone(),
        value,
    })
}

/// A canvas with a budget of cells.
struct Brush<'a> {
    out: &'a mut Canvas,
    left: usize,
}

impl Brush<'_> {
    /// Light a cell unless something brighter is there.
    fn put(&mut self, x: i64, y: i64, ch: char, hue: Rgb, light: f64) -> Result<(), String> {
        self.left = self
            .left
            .checked_sub(1)
            .ok_or("its marks cover the screen more often than a frame may")?;
        if let (Ok(x), Ok(y)) = (usize::try_from(x), usize::try_from(y)) {
            if x < self.out.w && y < self.out.h && ch != ' ' {
                self.out.glow(x, y, ch, hue, light.clamp(0.0, 1.0) as f32);
            }
        }
        Ok(())
    }

    fn text(&mut self, x: i64, y: i64, text: &str, hue: Rgb, light: f64) -> Result<(), String> {
        for (i, ch) in text.chars().take(self.out.w).enumerate() {
            self.put(x + i as i64, y, ch, hue, light)?;
        }
        Ok(())
    }
}

/// A position as a cell; a number that is none is refused.
fn cell(v: f64) -> Result<i64, String> {
    if v.is_finite() {
        Ok(v.clamp(-1e6, 1e6).floor() as i64)
    } else {
        Err("a mark stands at no number".into())
    }
}

fn ink(ch: char) -> Result<char, String> {
    if ch.is_ascii_punctuation() {
        Ok(ch)
    } else {
        Err(format!(
            "the ink {ch:?} is not punctuation; a scene writes no words of its own"
        ))
    }
}

fn hue(model: &Model, of: Option<&String>) -> Result<Rgb, String> {
    of.map_or(Ok(INK), |of| thing(model, of).map(|t| t.hue))
}

/// Paint the marks, in their order.
pub(super) fn paint(marks: &[Mark], model: &Model, out: &mut Canvas) -> Result<(), String> {
    if marks.len() > MOST {
        return Err(format!(
            "it placed {} marks; a frame has {MOST}",
            marks.len()
        ));
    }
    if marks
        .iter()
        .filter(|m| matches!(m, Mark::Field { .. }))
        .count()
        > 1
    {
        return Err("it placed two fields; a frame has one".into());
    }
    let (w, h) = (out.w as i64, out.h as i64);
    let left = (out.w * out.h * COATS).max(4096);
    let mut brush = Brush { out, left };
    for mark in marks {
        match mark {
            Mark::Drop { of, x, y, tail } => {
                let t = thing(model, of)?;
                let chars: Vec<char> = t.text.chars().collect();
                let (x, head) = (cell(*x)?, cell(*y)?);
                let tail = tail.clamp(1.0, 200.0);
                if chars.is_empty() || !(0..w).contains(&x) {
                    continue;
                }
                let top = (head - tail as i64).max(0);
                for row in top..=head.min(h - 1) {
                    // a character stays in the row it fell into: the head moves, the text does not
                    let ch = chars[row as usize % chars.len()];
                    let light = 1.0 - (head - row) as f64 / (tail + 1.0);
                    brush.put(x, row, ch, t.hue, light * light)?;
                }
            }
            Mark::Bar {
                of,
                x,
                width,
                level,
                cap,
            } => {
                let t = thing(model, of)?;
                let (x, width) = (cell(*x)?, cell(*width)?.clamp(1, w.max(1)));
                let base = h - 2; // the last row holds the labels
                let room = (base - 1).max(1) as f64;
                let rows = (level.clamp(0.0, 1.0) * room).round() as i64;
                for column in x..x + width {
                    for r in 0..rows {
                        let light = 0.35 + 0.65 * (r + 1) as f64 / room;
                        let ch = if r + 1 == rows { '=' } else { '#' };
                        brush.put(column, base - 1 - r, ch, t.hue, light)?;
                    }
                    if rows == 0 {
                        // a zero was measured too: a floor, not an absence
                        brush.put(column, base - 1, '_', t.hue, 0.45)?;
                    }
                    let cap = (cap.clamp(0.0, 1.0) * room).round() as i64;
                    if cap > rows {
                        brush.put(column, base - cap, '-', t.hue, 0.9)?;
                    }
                }
                let number = t.value.map(figure).unwrap_or_default();
                brush.text(x, base - rows - 1, &number, t.hue, 0.95)?;
                let label: String = t.text.chars().take(width as usize).collect();
                brush.text(x, h - 1, &label, t.hue, 0.6)?;
            }
            Mark::Trace { shift, beam, tail } => {
                trace(&mut brush, model, *shift, *beam, *tail)?;
            }
            Mark::Field { waves } => field(&mut brush, model, waves)?,
            Mark::Glyph {
                of,
                x,
                y,
                ink: ch,
                light,
            } => {
                let hue = hue(model, of.as_ref())?;
                brush.put(cell(*x)?, cell(*y)?, ink(*ch)?, hue, *light)?;
            }
            Mark::Line {
                of,
                x1,
                y1,
                x2,
                y2,
                ink: ch,
                light,
            } => {
                let (hue, ch) = (hue(model, of.as_ref())?, ink(*ch)?);
                let ends = (cell(*x1)?, cell(*y1)?, cell(*x2)?, cell(*y2)?);
                let steps = (ends.2 - ends.0).abs().max((ends.3 - ends.1).abs());
                // what lies off the screen is not walked to
                if steps > 4 * (w + h) {
                    return Err("a line runs far off the screen".into());
                }
                for i in 0..=steps {
                    let t = i as f64 / steps.max(1) as f64;
                    let at = |a: i64, b: i64| (a as f64 + (b - a) as f64 * t).round() as i64;
                    brush.put(at(ends.0, ends.2), at(ends.1, ends.3), ch, hue, *light)?;
                }
            }
            Mark::Word { of, x, y, light } => {
                let t = thing(model, of)?;
                let text = match t.value {
                    Some(v) => format!("{} {}", figure(v), t.text),
                    None => t.text,
                };
                brush.text(cell(*x)?, cell(*y)?, &text, t.hue, *light)?;
            }
        }
    }
    Ok(())
}

fn trace(brush: &mut Brush, model: &Model, shift: f64, beam: f64, tail: f64) -> Result<(), String> {
    let (w, h) = (brush.out.w as i64, brush.out.h as i64);
    let n = model.wave.len();
    let (lo, hi) = range(&model.wave);
    if !(shift.is_finite() && beam.is_finite() && tail.is_finite()) {
        return Err("a mark stands at no number".into());
    }
    if n == 0 || h < 4 {
        return Ok(());
    }
    let row = |x: i64| {
        let at = (x as f64 / w as f64 * n as f64 + shift).rem_euclid(n as f64);
        let i = (at.floor() as usize).min(n - 1);
        if n > 1 && i == n - 1 && at > i as f64 {
            return None; // between the newest sample and the oldest
        }
        let (a, b) = (model.wave[i], model.wave[(i + 1) % n]);
        let v = a + (b - a) * (at - i as f64);
        let part = if hi > lo { (v - lo) / (hi - lo) } else { 0.5 };
        Some((h as f64 - 2.0 - part * (h - 3) as f64).round() as i64)
    };
    let mut last = None;
    for x in 0..w {
        let Some(y) = row(x) else {
            last = None;
            continue;
        };
        let behind = (beam - x as f64 / w as f64).rem_euclid(1.0);
        let light = 1.0 - behind / tail.clamp(0.01, 1.0);
        let from = last.replace(y).unwrap_or(y);
        if light <= 0.0 {
            continue;
        }
        for r in from.min(y)..=from.max(y) {
            let ch = match (from == y, r == y, y < from) {
                (true, ..) => '-',
                (_, true, true) => '/',
                (_, true, false) => '\\',
                _ => '|',
            };
            brush.put(x, r, ch, model.mood.rgb(), light)?;
        }
    }
    Ok(())
}

/// Steps the field's values are sorted into to find where one share ends.
const STEPS: usize = 4096;

/// The glyphs of a field, from faint to dense. None is blank: a blank would take its area away
/// from the verdict that holds it.
const RAMP: &[u8] = b".,:;-=+*#%@";

fn field(brush: &mut Brush, model: &Model, waves: &[Wave]) -> Result<(), String> {
    if waves.is_empty() || waves.len() > 8 {
        return Err(format!(
            "a field of {} waves; it has one to eight",
            waves.len()
        ));
    }
    let (w, h) = (brush.out.w, brush.out.h);
    let mut values = Vec::with_capacity(w * h);
    let mut held = vec![0usize; STEPS];
    for row in 0..h {
        for column in 0..w {
            let (x, y) = (column as f64, row as f64 * 2.0); // a cell is twice as tall as wide
            let sum: f64 = waves
                .iter()
                .map(|v| {
                    let away = if v.ring == 0.0 {
                        0.0
                    } else {
                        (x - v.cx).hypot(y - v.cy * 2.0) * v.ring
                    };
                    (x * v.x + y * v.y + away + v.phase).sin()
                })
                .sum();
            let value = (sum / waves.len() as f64 + 1.0) / 2.0;
            if !value.is_finite() {
                return Err("a mark stands at no number".into());
            }
            let step = ((value * STEPS as f64) as usize).min(STEPS - 1);
            held[step] += 1;
            values.push((value, step));
        }
    }
    // cut the field where the verdicts' shares of the screen end, whatever the waves are
    let shares = model.shares();
    let mut verdicts = vec![Verdict::Unknown; STEPS];
    let mut below = 0;
    for (step, count) in held.iter().enumerate() {
        let middle = (below as f32 + *count as f32 / 2.0) / (w * h).max(1) as f32;
        below += count;
        let mut end = 0.0;
        for (verdict, share) in Verdict::ALL.iter().zip(shares).filter(|(_, s)| *s > 0.0) {
            end += share;
            verdicts[step] = *verdict;
            if middle <= end {
                break;
            }
        }
    }
    for (i, (value, step)) in values.into_iter().enumerate() {
        let shade = (value * 1.6 - 0.3).clamp(0.0, 1.0);
        let ch = RAMP[(shade * (RAMP.len() - 1) as f64).round() as usize] as char;
        let (x, y) = ((i % w) as i64, (i / w) as i64);
        brush.put(x, y, ch, verdicts[step].rgb(), 0.25 + 0.6 * shade)?;
    }
    Ok(())
}
