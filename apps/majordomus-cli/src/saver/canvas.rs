//! The canvas: a grid of ASCII cells, each a glyph, a hue and a luminance.
//!
//! Luminance is what makes ASCII look like light. A cell's colour is its hue scaled by its
//! luminance, with the brightest cells bleached toward white like the head of a beam; and a
//! cross-fade keeps, cell by cell, whichever of two canvases is brighter at its weight. No
//! cell ever changes its hue by blending: a fading `fail` is a darker red, never a brown.

use std::sync::OnceLock;

use crate::design::{contrast, DesignSystem};
use crate::environment::text::{sanitise, width};

/// The glyph a cell may hold: one printable column. Text comes out of answers and scripts and
/// is not trusted, so a control character, an escape, a bidirectional override, a combining
/// mark or a wide character becomes `?` rather than moving the cursor or the grid.
fn glyph(ch: char) -> char {
    if matches!(ch, ' '..='~') {
        return ch;
    }
    let mut buf = [0u8; 4];
    let text: &str = ch.encode_utf8(&mut buf);
    if sanitise(text) == text && width(text) == 1 {
        ch
    } else {
        '?'
    }
}

/// A 24-bit colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Rgb(pub(crate) u8, pub(crate) u8, pub(crate) u8);

/// The colour the compiled design names, as eight-bit sRGB: the one declaration every surface
/// reads (`share/design/tokens.yaml`), so the saver chooses no colour of its own. A design
/// that cannot be read draws black, which on the saver's black ground is nothing at all.
pub(crate) fn designed(pick: impl FnOnce(&'static DesignSystem) -> Option<String>) -> Rgb {
    let literal = DesignSystem::compiled().ok().and_then(pick);
    let rgb = literal.as_deref().and_then(contrast::srgb8);
    rgb.map(|[r, g, b]| Rgb(r, g, b)).unwrap_or_default()
}

impl Rgb {
    /// The brightest light, for a beam's head: the design's white.
    pub(crate) fn white() -> Rgb {
        static WHITE: OnceLock<Rgb> = OnceLock::new();
        *WHITE.get_or_init(|| designed(|d| d.palette_value("white").map(str::to_string)))
    }

    /// This colour moved toward `other` by `t` in `[0, 1]`.
    pub(crate) fn mix(self, other: Rgb, t: f32) -> Rgb {
        let t = t.clamp(0.0, 1.0);
        let m = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgb(m(self.0, other.0), m(self.1, other.1), m(self.2, other.2))
    }

    /// This colour at luminance `lum`: scaled toward black, and above 0.9 bleached toward
    /// white, the way a phosphor's brightest point reads.
    pub(crate) fn at(self, lum: f32) -> Rgb {
        let lum = lum.clamp(0.0, 1.0);
        let scaled = Rgb(0, 0, 0).mix(self, lum.powf(1.35));
        if lum > 0.9 {
            scaled.mix(Rgb::white(), (lum - 0.9) * 6.0)
        } else {
            scaled
        }
    }
}

/// One cell: a glyph, the hue of what it stands for, and how bright it is now.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Cell {
    /// The glyph.
    pub(crate) ch: char,
    /// The hue at full luminance.
    pub(crate) hue: Rgb,
    /// `0` is dark, `1` is fresh.
    pub(crate) lum: f32,
}

impl Cell {
    /// A dark cell.
    pub(crate) const DARK: Cell = Cell {
        ch: ' ',
        hue: Rgb(0, 0, 0),
        lum: 0.0,
    };

    /// The colour the cell shows.
    pub(crate) fn colour(&self) -> Rgb {
        self.hue.at(self.lum)
    }

    /// Whether anything is visible.
    pub(crate) fn lit(&self) -> bool {
        self.ch != ' ' && self.lum > 0.02
    }
}

/// A grid of cells, row by row.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Canvas {
    /// Columns.
    pub(crate) w: usize,
    /// Rows.
    pub(crate) h: usize,
    cells: Vec<Cell>,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas::new(0, 0)
    }
}

impl Canvas {
    /// A dark canvas.
    pub(crate) fn new(w: usize, h: usize) -> Self {
        Canvas {
            w,
            h,
            cells: vec![Cell::DARK; w * h],
        }
    }

    /// The cell at a position; a dark one outside the grid.
    pub(crate) fn get(&self, x: usize, y: usize) -> Cell {
        if x < self.w && y < self.h {
            self.cells[y * self.w + x]
        } else {
            Cell::DARK
        }
    }

    /// Put a glyph; outside the grid it is dropped.
    pub(crate) fn put(&mut self, x: usize, y: usize, ch: char, hue: Rgb, lum: f32) {
        if x < self.w && y < self.h {
            self.cells[y * self.w + x] = Cell {
                ch: glyph(ch),
                hue,
                lum,
            };
        }
    }

    /// Put a glyph only where it would be brighter than what is there.
    pub(crate) fn glow(&mut self, x: usize, y: usize, ch: char, hue: Rgb, lum: f32) {
        if self.get(x, y).lum <= lum {
            self.put(x, y, ch, hue, lum);
        }
    }

    /// Write text from a position, one glyph per cell, clipped at the edge.
    pub(crate) fn text(&mut self, x: usize, y: usize, text: &str, hue: Rgb, lum: f32) {
        for (i, ch) in text.chars().enumerate() {
            self.put(x + i, y, ch, hue, lum);
        }
    }

    /// The cross-fade of `a` into `b` at `t`: per cell, the brighter of the two at its weight.
    pub(crate) fn blend(a: &Canvas, b: &Canvas, t: f32) -> Canvas {
        let t = t.clamp(0.0, 1.0);
        let mut out = Canvas::new(a.w.min(b.w), a.h.min(b.h));
        for y in 0..out.h {
            for x in 0..out.w {
                let (ca, cb) = (a.get(x, y), b.get(x, y));
                // each is whole at the middle, so the screen does not dip on the way
                let (la, lb) = (
                    ca.lum * (2.0 - 2.0 * t).min(1.0),
                    cb.lum * (2.0 * t).min(1.0),
                );
                let (c, l) = if la >= lb { (ca, la) } else { (cb, lb) };
                if c.lit() {
                    out.put(x, y, c.ch, c.hue, l);
                }
            }
        }
        out
    }

    /// The rows as plain text, trailing blanks trimmed: what `--once` prints with no colour,
    /// and what a test reads.
    pub(crate) fn plain(&self) -> String {
        let mut out = String::new();
        for y in 0..self.h {
            let row: String = (0..self.w)
                .map(|x| {
                    let c = self.get(x, y);
                    if c.lit() {
                        c.ch
                    } else {
                        ' '
                    }
                })
                .collect();
            out.push_str(row.trim_end());
            out.push('\n');
        }
        out
    }

    /// Every lit cell, for a test or an adapter that draws its own way.
    pub(crate) fn lit_cells(&self) -> impl Iterator<Item = (usize, usize, Cell)> + '_ {
        self.cells
            .iter()
            .enumerate()
            .filter(|(_, c)| c.lit())
            .map(move |(i, c)| (i % self.w, i / self.w, *c))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fading_cell_keeps_its_hue_and_goes_dark() {
        let red = Rgb(255, 0, 0);
        let mut c = Canvas::new(3, 1);
        c.put(1, 0, 'x', red, 1.0);
        // fresh, it is bleached toward white, like a beam's head
        let fresh = c.get(1, 0).colour();
        assert!(fresh.0 > 200 && fresh.1 > 100);
        c.put(1, 0, 'x', red, 0.5);
        let half = c.get(1, 0).colour();
        assert!(half.0 > 0 && half.1 == 0 && half.2 == 0);
        c.put(1, 0, 'x', red, 0.01);
        assert!(!c.get(1, 0).lit());
        assert_eq!(c.plain(), "\n");
    }

    #[test]
    fn nothing_that_moves_the_cursor_reaches_a_cell() {
        let mut c = Canvas::new(12, 1);
        c.text(
            0,
            0,
            "a\u{1b}[2J\u{7}\u{9b}\u{202e}\u{754c}\u{159}",
            Rgb(9, 9, 9),
            1.0,
        );
        assert_eq!(c.plain(), "a?[2J????\u{159}\n");
    }

    #[test]
    fn a_blend_keeps_the_brighter_cell_at_its_weight() {
        let mut a = Canvas::new(2, 1);
        let mut b = Canvas::new(2, 1);
        a.put(0, 0, 'a', Rgb(1, 1, 1), 1.0);
        b.put(0, 0, 'b', Rgb(2, 2, 2), 1.0);
        b.put(1, 0, 'c', Rgb(2, 2, 2), 1.0);
        assert_eq!(Canvas::blend(&a, &b, 0.2).plain(), "ac\n");
        assert_eq!(Canvas::blend(&a, &b, 0.8).plain(), "bc\n");
    }

    /// The default canvas is the empty one, and a cell asked for outside a grid is dark.
    #[test]
    fn the_default_is_empty_and_outside_the_grid_is_dark() {
        let empty = Canvas::default();
        assert_eq!((empty.w, empty.h), (0, 0));
        assert_eq!(empty.get(0, 0), Cell::DARK);
        let mut c = Canvas::new(2, 1);
        c.put(0, 0, 'a', Rgb(1, 1, 1), 1.0);
        assert_eq!(c.get(2, 0), Cell::DARK);
        assert_eq!(c.get(0, 1), Cell::DARK);
    }
}
