//! The flash limiter: no part of the screen brightens and darkens faster than three times a
//! second, whatever a scene, a fade or a resize does.
//!
//! WCAG 2.3.1 counts a flash as a pair of opposing changes in luminance of a tenth or more. The
//! screen is cut into tiles, and each tile remembers which way its luminance last swung and
//! when. A swing back that comes sooner than [`SPACING`] after the last one is not shown: the tile
//! is dimmed to where it was, or held from brightening, until its time has come. It is the last
//! thing done to a frame before it is compared with what the screen shows.

use super::canvas::Canvas;

/// The least milliseconds between two opposing swings of a tile: at most three in any second.
pub(crate) const SPACING: u64 = 334;

/// The change of mean luminance that counts as a swing.
const SWING: f32 = 0.1;

/// A tile's size in cells.
const TILE: (usize, usize) = (16, 6);

#[derive(Debug, Clone, Copy)]
struct Tile {
    /// The furthest its luminance has gone the way it last swung.
    extreme: f32,
    /// Whether that was upward.
    rising: bool,
    /// When it last swung, in milliseconds.
    at: u64,
}

/// The limiter of one screen.
#[derive(Debug, Default)]
pub(crate) struct Limiter {
    tiles: Vec<Tile>,
    size: (usize, usize),
}

/// What a tile may show: its luminance `want` at `now`, in milliseconds, or the nearest the spacing allows.
fn admit(tile: &mut Tile, want: f32, now: u64) -> f32 {
    let on = if tile.rising {
        want - tile.extreme
    } else {
        tile.extreme - want
    };
    if on >= 0.0 {
        tile.extreme = want;
        return want;
    }
    if -on < SWING {
        return want;
    }
    if now >= tile.at + SPACING {
        *tile = Tile {
            extreme: want,
            rising: !tile.rising,
            at: now,
        };
        return want;
    }
    // just short of a swing, the way it came from
    let short = SWING * 0.99;
    if tile.rising {
        tile.extreme - short
    } else {
        tile.extreme + short
    }
}

impl Limiter {
    /// Hold `canvas` to the spacing, `now` being seconds on a clock that does not go back.
    pub(crate) fn hold(&mut self, canvas: &mut Canvas, shown: &Canvas, now: f64) {
        let now = (now.max(0.0) * 1000.0) as u64;
        let across = canvas.w.div_ceil(TILE.0);
        let count = across * canvas.h.div_ceil(TILE.1);
        let fresh = self.size != (canvas.w, canvas.h);
        if fresh {
            self.size = (canvas.w, canvas.h);
            self.tiles.clear();
        }
        for i in 0..count {
            let (x0, y0) = (i % across * TILE.0, i / across * TILE.1);
            let cells: Vec<(usize, usize)> = (y0..(y0 + TILE.1).min(canvas.h))
                .flat_map(|y| (x0..(x0 + TILE.0).min(canvas.w)).map(move |x| (x, y)))
                .collect();
            let mean = |c: &Canvas| {
                cells.iter().map(|(x, y)| c.get(*x, *y).lum).sum::<f32>() / cells.len() as f32
            };
            let want = mean(canvas);
            if fresh {
                self.tiles.push(Tile {
                    extreme: want,
                    rising: true,
                    at: now,
                });
                continue;
            }
            let may = admit(&mut self.tiles[i], want, now);
            if may < want {
                for (x, y) in &cells {
                    let c = canvas.get(*x, *y);
                    canvas.put(*x, *y, c.ch, c.hue, c.lum * may / want);
                }
            } else if may > want {
                // too dark too soon: what was there leaves only as far as it may
                let was = mean(shown);
                let part = if was > want {
                    ((may - want) / (was - want)).min(1.0)
                } else {
                    0.0
                };
                for (x, y) in &cells {
                    let (c, old) = (canvas.get(*x, *y), shown.get(*x, *y));
                    let lum = c.lum + (old.lum - c.lum) * part;
                    let from = if old.lum > c.lum { old } else { c };
                    canvas.put(*x, *y, from.ch, from.hue, lum);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::canvas::Rgb;
    use super::*;

    fn lit(lum: f32) -> Canvas {
        let mut c = Canvas::new(32, 12);
        for y in 0..12 {
            c.text(0, y, &"#".repeat(32), Rgb(200, 200, 200), lum);
        }
        c
    }

    fn swings(show: impl Fn(usize) -> f32, frames: usize, rate: f64) -> Vec<f64> {
        let (mut limiter, mut shown) = (Limiter::default(), Canvas::new(32, 12));
        let (mut extreme, mut rising, mut at) = (0.0f32, true, Vec::new());
        for i in 0..frames {
            let now = i as f64 / rate;
            let mut c = lit(show(i));
            limiter.hold(&mut c, &shown, now);
            let lum = c.get(0, 0).lum;
            let on = if rising { lum - extreme } else { extreme - lum };
            if on >= 0.0 {
                extreme = lum;
            } else if -on >= SWING {
                (extreme, rising) = (lum, !rising);
                at.push(now);
            }
            shown = c;
        }
        at
    }

    #[test]
    fn a_strobe_is_held_to_three_swings_a_second() {
        let at = swings(|i| if i % 2 == 0 { 0.9 } else { 0.1 }, 300, 30.0);
        assert!(!at.is_empty(), "nothing moved at all");
        for pair in at.windows(2) {
            assert!(pair[1] - pair[0] >= 0.333, "{pair:?}");
        }
    }

    #[test]
    fn a_slow_change_passes_as_it_is() {
        let slow = |i: usize| 0.5 + 0.4 * (i as f32 / 30.0).sin();
        let (mut limiter, mut shown) = (Limiter::default(), Canvas::new(32, 12));
        for i in 0..300 {
            let mut c = lit(slow(i));
            limiter.hold(&mut c, &shown, i as f64 / 30.0);
            assert!((c.get(0, 0).lum - slow(i)).abs() < 1e-4, "frame {i}");
            shown = c;
        }
    }

    /// What `proofs/Flash.lean` proves holds of this code as far as the two agree; they are
    /// asked the same two thousand questions.
    #[test]
    fn the_limiter_decides_as_the_model_that_is_proved() {
        let table = crate::synthetic::crate_share().join("../proofs/tables/flash.txt");
        let table = std::fs::read_to_string(table).expect("the model's table");
        let mut tile = Tile {
            extreme: 0.497,
            rising: true,
            at: 0,
        };
        let mut asked = 0;
        for line in table.lines().filter(|l| !l.starts_with('#')) {
            let words: Vec<&str> = line.split(' ').collect();
            let number = |i: usize| words[i].parse::<u32>().expect("a number");
            let shown = admit(&mut tile, number(1) as f32 / 1000.0, number(0).into());
            assert!(
                (f64::from(shown) * 1000.0 - f64::from(number(2))).abs() < 0.01,
                "{line}: {shown}"
            );
            assert_eq!(tile.rising.to_string(), words[3], "{line}");
            asked += 1;
        }
        assert_eq!(asked, 2000);
    }

    /// A darkening held back too soon, over a screen that already showed less than the frame
    /// wants, keeps the frame as it is: there is nothing brighter to leave behind.
    #[test]
    fn a_held_darkening_over_a_darker_screen_keeps_the_frame() {
        let mut limiter = Limiter::default();
        let mut first = lit(0.9);
        limiter.hold(&mut first, &Canvas::new(32, 12), 0.0);
        let mut next = lit(0.1);
        limiter.hold(&mut next, &Canvas::new(32, 12), 0.01);
        assert!(
            (next.get(0, 0).lum - 0.1).abs() < 1e-6,
            "{:?}",
            next.get(0, 0)
        );
        assert_eq!(next.get(0, 0).ch, '#');
    }

    #[test]
    fn an_admitted_swing_is_never_sooner_than_the_spacing() {
        let mut tile = Tile {
            extreme: 0.5,
            rising: true,
            at: 0,
        };
        let mut last = 0;
        for i in 0..2000u32 {
            let now = u64::from(i) * 11;
            let want = (i.wrapping_mul(2_654_435_761) >> 16 & 0xff) as f32 / 255.0;
            let before = tile.rising;
            admit(&mut tile, want, now);
            if tile.rising != before {
                assert!(now - last >= SPACING, "{now} after {last}");
                last = now;
            }
        }
    }
}
