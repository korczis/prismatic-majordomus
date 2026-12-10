//! The drawing kit of `mesh top`: text measured in terminal cells, cut and padded to an exact
//! width, and the small charts (sparklines, bars, gauges, column charts) the panels are made
//! of.
//!
//! Every function here returns plain text. Its meaning becomes a style in [`super::style`],
//! a property of the cells the renderer draws it into, which moves no character; so a
//! panel's geometry is decided here alone, and a width is always a count of terminal cells, never of bytes or `char`s
//! (a CJK character takes two cells and a combining accent none).

use crate::environment::text::{char_width, width};

/// The eight levels of a sparkline, lowest first.
pub const SPARK: [char; 8] = ['▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

/// The partial blocks of a bar, an eighth at a time.
const EIGHTHS: [char; 8] = [' ', '▏', '▎', '▍', '▌', '▋', '▊', '▉'];

/// The terminal cells `s` takes.
pub fn cells(s: &str) -> usize {
    width(s)
}

/// `s` cut or padded to exactly `n` terminal cells. A wide character that would cross the
/// edge is left out and its cell padded.
pub fn fit(s: &str, n: usize) -> String {
    let mut out = String::with_capacity(n);
    let mut used = 0;
    for c in s.chars() {
        let w = char_width(c);
        if used + w > n {
            break;
        }
        out.push(c);
        used += w;
    }
    out.extend(std::iter::repeat_n(' ', n - used));
    out
}

/// One line of at most `n` cells, cut with `…` when longer. Line breaks and tabs become one
/// space, and every other control character a `?`, so a peer's text never reaches the
/// terminal as a control sequence.
pub fn clip(s: &str, n: usize) -> String {
    let mut flat = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if matches!(c, '\r' | '\n' | '\t') {
            // a break and the blanks around it are one space, so runs of spaces still align
            while flat.ends_with(' ') {
                flat.pop();
            }
            while chars.peek().is_some_and(|c| c.is_whitespace()) {
                chars.next();
            }
            flat.push(' ');
        } else if c.is_control() {
            flat.push('?');
        } else {
            flat.push(c);
        }
    }
    if cells(&flat) <= n {
        return flat;
    }
    let mut cut = fit(&flat, n.saturating_sub(1));
    while cut.ends_with(' ') {
        cut.pop();
    }
    cut.push('…');
    cut
}

/// `s` left-aligned in `n` cells: padded when shorter, left as it is when longer.
pub fn ljust(s: &str, n: usize) -> String {
    let w = cells(s);
    if w >= n {
        s.to_string()
    } else {
        format!("{s}{}", " ".repeat(n - w))
    }
}

/// `s` right-aligned in `n` cells: padded when shorter, left as it is when longer.
pub fn rjust(s: &str, n: usize) -> String {
    let w = cells(s);
    if w >= n {
        s.to_string()
    } else {
        format!("{}{s}", " ".repeat(n - w))
    }
}

/// A number in at most four or five cells: `9999`, `30k`, `30M`.
pub fn short(v: f64) -> String {
    if v < 1e4 {
        format!("{v:.0}")
    } else if v < 1e7 {
        format!("{:.0}k", v / 1e3)
    } else {
        format!("{:.0}M", v / 1e6)
    }
}

/// A duration in milliseconds as a short age: `45s`, `12m`, `5h`, `3d`.
pub fn ago(ms: f64) -> String {
    let s = ms / 1000.0;
    if s < 90.0 {
        format!("{s:.0}s")
    } else if s < 5400.0 {
        format!("{:.0}m", s / 60.0)
    } else if s < 172_800.0 {
        format!("{:.0}h", s / 3600.0)
    } else {
        format!("{:.0}d", s / 86_400.0)
    }
}

/// A sparkline of the samples there are, the newest `width` of them, scaled from the lowest
/// to the highest; a steady series is drawn at mid height.
pub fn spark(vals: &[Option<f64>], width: usize) -> String {
    let vals: Vec<f64> = vals.iter().flatten().copied().collect();
    let vals = &vals[vals.len().saturating_sub(width)..];
    let lo = vals.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = vals.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    vals.iter()
        .map(|v| {
            if hi == lo {
                SPARK[3]
            } else {
                SPARK[(((v - lo) / (hi - lo)) * 7.0) as usize]
            }
        })
        .collect()
}

/// A horizontal bar of `v` out of `vmax` in exactly `width` cells, in eighths, the rest `·`.
pub fn bar(v: f64, vmax: f64, width: usize) -> String {
    let n = (v / vmax.max(f64::MIN_POSITIVE) * width as f64).clamp(0.0, width as f64);
    let whole = n as usize;
    let mut s = "█".repeat(whole);
    if whole < width {
        let frac = EIGHTHS[((n - whole as f64) * 8.0) as usize];
        if frac != ' ' {
            s.push(frac);
        }
    }
    let used = s.chars().count();
    s + "·".repeat(width - used).as_str()
}

/// A percentage as a bar of `width` cells and the number: `████····  50%`; unknown is dots
/// and a dash, in the same cells.
pub fn gauge(pct: Option<f64>, width: usize) -> String {
    match pct {
        None => format!("{}   — ", "·".repeat(width)),
        Some(p) => format!("{} {p:3.0}%", bar(p, 100.0, width)),
    }
}

/// A column chart of `height` rows and `width` columns over one sample a minute, the newest
/// on the right, with its top and bottom labelled and a time axis below.
///
/// Each row holds eight levels. A sampled zero is a dot on the bottom row and a minute with
/// no sample a gap. Counts start at zero; with `floor_auto`, a busy series that never falls
/// near zero starts from a round floor below its minimum, labelled, so that its shape shows.
pub fn columns(
    series: &[Option<f64>],
    height: usize,
    width: usize,
    floor_auto: bool,
) -> Vec<String> {
    let vals = &series[series.len().saturating_sub(width)..];
    let nums: Vec<f64> = vals.iter().flatten().copied().collect();
    if nums.is_empty() {
        let mut rows = vec![format!("{:>5} ┤{}", "", ljust("no samples yet", width))];
        rows.extend((1..height).map(|_| format!("{:>5} ┤", "")));
        rows.push(format!("      ╰{}", "─".repeat(width)));
        return rows;
    }
    let max = nums.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let min = nums.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = if max == 0.0 { 1.0 } else { max };
    let mut base = 0.0;
    if floor_auto && min > hi * 0.4 {
        let digits = format!("{}", (hi - min + 1.0) as i64).len();
        let step = 10f64.powi(digits.saturating_sub(1) as i32);
        base = ((min * 0.9) / step).floor() * step;
    }
    let mut padded: Vec<Option<f64>> = vec![None; width - vals.len()];
    padded.extend_from_slice(vals);
    let mut rows = Vec::with_capacity(height + 1);
    for r in 0..height {
        let floor = ((height - 1 - r) * 8) as f64;
        let row: String = padded
            .iter()
            .map(|v| match v {
                None => ' ',
                Some(v) => {
                    let fill = (v - base) / (hi - base).max(1e-9) * (height * 8) as f64 - floor;
                    if fill >= 8.0 {
                        '█'
                    } else if fill >= 1.0 {
                        [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇'][fill as usize]
                    } else if r == height - 1 {
                        '·'
                    } else {
                        ' '
                    }
                }
            })
            .collect();
        let label = if r == 0 {
            short(hi)
        } else if r == height - 1 {
            short(base)
        } else {
            String::new()
        };
        rows.push(format!("{label:>5} ┤{row}"));
    }
    let (left, right) = (format!(" -{}m ", nums.len()), " now ");
    let axis = if width > cells(&left) + right.len() + 2 {
        format!(
            "─{left}{}{right}─",
            "─".repeat(width - cells(&left) - right.len() - 2)
        )
    } else {
        "─".repeat(width)
    };
    rows.push(format!("      ╰{axis}"));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn widths_are_terminal_cells() {
        assert_eq!(cells("日本語"), 6);
        assert_eq!(cells("cafe\u{301}"), 4);
        assert_eq!(
            fit("日本語", 5),
            "日本 ",
            "a wide character never crosses the edge"
        );
        assert_eq!(fit("ab", 4), "ab  ");
        assert_eq!(ljust("ab", 4), "ab  ");
        assert_eq!(ljust("abcdef", 4), "abcdef");
        assert_eq!(rjust("ab", 4), "  ab");
        assert_eq!(rjust("abcdef", 4), "abcdef");
    }

    #[test]
    fn a_clipped_line_is_one_line_with_no_control_character() {
        assert_eq!(clip("a \n\t b", 10), "a b");
        assert_eq!(clip("x\u{1b}]0;t\u{7}y", 20), "x?]0;t?y");
        assert_eq!(clip("abcdefgh", 5), "abcd…");
        assert_eq!(
            clip("ab  cdefgh", 4),
            "ab…",
            "trailing blanks go before the ellipsis"
        );
        assert_eq!(clip("日本語", 4), "日…");
    }

    #[test]
    fn numbers_and_ages_are_short() {
        assert_eq!(short(42.0), "42");
        assert_eq!(short(30_000.0), "30k");
        assert_eq!(short(30_000_000.0), "30M");
        assert_eq!(ago(45_000.0), "45s");
        assert_eq!(ago(12.0 * 60_000.0), "12m");
        assert_eq!(ago(5.0 * 3_600_000.0), "5h");
        assert_eq!(ago(3.0 * 86_400_000.0), "3d");
    }

    #[test]
    fn sparks_bars_and_gauges_take_their_width() {
        assert_eq!(spark(&[Some(1.0), None, Some(2.0), Some(3.0)], 2), "▁█");
        assert_eq!(
            spark(&[Some(5.0), Some(5.0)], 8),
            "▄▄",
            "a steady series sits mid height"
        );
        assert_eq!(spark(&[], 8), "");
        assert_eq!(bar(50.0, 100.0, 8), "████····");
        assert_eq!(bar(55.0, 100.0, 8), "████▍···");
        assert_eq!(bar(200.0, 100.0, 4), "████", "a bar never overflows");
        assert_eq!(bar(-1.0, 100.0, 3), "···");
        assert_eq!(
            bar(1.0, 0.0, 3),
            "███",
            "a zero maximum is no division by zero"
        );
        assert_eq!(gauge(Some(50.0), 4), "██··  50%");
        assert_eq!(gauge(None, 4), "····   — ");
        assert_eq!(cells(&gauge(Some(5.0), 8)), cells(&gauge(None, 8)));
    }

    #[test]
    fn a_column_chart_has_its_height_width_labels_and_axis() {
        let rows = columns(&[Some(0.0), None, Some(4.0), Some(8.0)], 2, 10, false);
        assert_eq!(rows.len(), 3);
        for r in &rows {
            assert_eq!(cells(r), 17, "{r:?}");
        }
        assert_eq!(rows[0], "    8 ┤         █");
        assert_eq!(rows[1], "    0 ┤      · ██");
        assert_eq!(
            rows[2], "      ╰──────────",
            "too narrow for the axis labels"
        );
        let wide = columns(&[Some(1.0), Some(2.0), Some(3.0)], 1, 14, false);
        assert_eq!(
            wide[1], "      ╰─ -3m ── now ─",
            "the axis names how far back it reaches"
        );
        // a busy series starts from a labelled floor so that its shape shows
        let busy = columns(&[Some(900.0), Some(1000.0)], 2, 20, true);
        assert!(busy[1].starts_with("  800 ┤"), "{busy:?}");
        // a series of zeroes is dots on the bottom row
        assert_eq!(columns(&[Some(0.0)], 1, 3, false)[0], "    1 ┤  ·");
        // nothing sampled yet says so, in the same rows
        let empty = columns(&[None, None], 3, 16, false);
        assert_eq!(empty.len(), 4);
        assert_eq!(empty[0], "      ┤no samples yet  ");
    }
}
