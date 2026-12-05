//! The page of `mesh top`: boxes with rounded corners, set side by side and stacked so that
//! the page is exactly the width and height it was given, every line the same number of
//! terminal cells.
//!
//! A wide page (150 columns and 28 rows of body or more) is a grid: the NOW strip across the
//! top, MACHINES beside BLACKBOARD, four columns (TRENDS, SESSIONS, COOPERATION, GITHUB), and
//! WORK beside CHANGES, COORDINATION, SIGNALS and SPARKLINES. A smaller one stacks the most
//! important panels and drops the least. A zoomed panel takes the whole body.

use super::draw::{cells, clip, fit};
use super::model::Overview;
use super::panels::{header, panel, View};

/// A box `width` cells wide around `lines`, its title in the top edge.
pub fn boxed(title: &str, lines: &[String], width: usize) -> Vec<String> {
    let title = clip(title, width.saturating_sub(6));
    let mut out = vec![format!(
        "╭─ {title} {}╮",
        "─".repeat(width.saturating_sub(cells(&title) + 5))
    )];
    for l in lines {
        out.push(format!("│ {} │", fit(&clip(l, width - 4), width - 4)));
    }
    out.push(format!("╰{}╯", "─".repeat(width - 2)));
    out
}

/// A box of exactly `h` rows; what does not fit is counted on its last line, with the key
/// that shows it all.
pub fn boxh(title: &str, lines: &[String], width: usize, h: usize) -> Vec<String> {
    let inner = h.saturating_sub(2);
    let mut body: Vec<String> = lines.iter().take(inner).cloned().collect();
    if lines.len() > inner && inner > 0 {
        let key = title
            .strip_prefix('[')
            .and_then(|t| t.chars().next())
            .filter(|_| title.as_bytes().get(2) == Some(&b']'));
        let more = format!(
            "… {} more{}",
            lines.len() - inner + 1,
            key.map_or_else(String::new, |k| format!(" · key {k} shows all"))
        );
        body[inner - 1] = clip(&more, width - 4);
    }
    body.resize(inner, String::new());
    boxed(title, &body, width)
}

/// Columns of lines side by side, `gap` cells apart; a shorter column is padded with blanks
/// of its own width.
pub fn hjoin(cols: &[(Vec<String>, usize)], gap: usize) -> Vec<String> {
    let n = cols.iter().map(|(c, _)| c.len()).max().unwrap_or(0);
    (0..n)
        .map(|i| {
            cols.iter()
                .map(|(c, w)| c.get(i).cloned().unwrap_or_else(|| " ".repeat(*w)))
                .collect::<Vec<_>>()
                .join(&" ".repeat(gap))
        })
        .collect()
}

/// Boxes stacked in one column of exactly `h` rows, sharing the rows out one at a time: a
/// box that overflows keeps at least two lines.
pub fn vstack(parts: &[(String, Vec<String>)], width: usize, h: usize) -> Vec<String> {
    let need: Vec<usize> = parts.iter().map(|(_, l)| l.len() + 2).collect();
    let mut alloc: Vec<usize> = need.iter().map(|n| (*n).min(4)).collect();
    let mut spare = h.saturating_sub(alloc.iter().sum());
    while spare > 0 && alloc.iter().zip(&need).any(|(a, n)| a < n) {
        for i in 0..parts.len() {
            if spare > 0 && alloc[i] < need[i] {
                alloc[i] += 1;
                spare -= 1;
            }
        }
    }
    if let Some(last) = alloc.last_mut() {
        *last += spare;
    }
    let mut out = Vec::new();
    // every box is given at least its frame: a part has two lines of frame at the least
    for ((t, ls), a) in parts.iter().zip(alloc) {
        out.extend(boxh(t, ls, width, a));
    }
    out.resize(out.len().max(h), " ".repeat(width));
    out.truncate(h);
    out
}

/// One page of `width` × `height` cells: the header, then the grid, the stack or one zoomed
/// panel, then the footer when there is one.
pub fn page(
    m: &Overview,
    view: &View,
    width: usize,
    height: usize,
    zoom: Option<char>,
    tags: &[String],
    footer: Option<&str>,
) -> Vec<String> {
    let foot = usize::from(footer.is_some());
    let mut out = header(m, width, tags);
    let body_h = height.saturating_sub(out.len() + foot);
    if let Some(k) = zoom {
        let (t, ls) = panel(m, view, k, width - 4, 6);
        out.extend(boxh(&t, &ls, width, body_h));
    } else if width >= 150 && body_h >= 28 {
        out.extend(grid(m, view, width, body_h));
    } else {
        out.extend(stacked(m, view, width, body_h));
    }
    out.truncate(height - foot);
    out.resize(height - foot, " ".repeat(width));
    if let Some(f) = footer {
        out.push(fit(&clip(f, width), width));
    }
    out
}

/// The wide page.
fn grid(m: &Overview, view: &View, width: usize, h: usize) -> Vec<String> {
    let gap = 1;
    let (tn, ln) = panel(m, view, 'n', width - 4, 6);
    let mut out = boxh(&tn, &ln, width, (ln.len() + 2).min(8));
    // row A: machines beside the blackboard, the taller of the two deciding the height
    let (_, wide) = panel(m, view, '1', 200, 0);
    let wa = (width - 46).min(cells(&wide[0]) + 4);
    let (tm, lm) = panel(m, view, '1', wa - 4, 0);
    let wb = width - wa - gap;
    let (tb, lb) = panel(m, view, 'b', wb - 4, 0);
    let ha = (lm.len().max(lb.len()) + 2).min(6.max(h.saturating_sub(out.len()) / 2));
    out.extend(hjoin(
        &[(boxh(&tm, &lm, wa, ha), wa), (boxh(&tb, &lb, wb, ha), wb)],
        gap,
    ));
    // row B: trends, sessions, cooperation, github
    let rest = h.saturating_sub(out.len());
    let hb = (rest / 2).clamp(9, 14);
    let c = (width - 3 * gap) / 4;
    let ws = [c, c, c, width - 3 * gap - 3 * c];
    let ch = (hb.saturating_sub(6) / 2).max(1);
    let cols: Vec<(Vec<String>, usize)> = ['4', '5', '6', '7']
        .iter()
        .zip(ws)
        .map(|(k, w)| {
            let (t, ls) = panel(m, view, *k, w - 4, ch);
            (boxh(&t, &ls, w, hb), w)
        })
        .collect();
    out.extend(hjoin(&cols, gap));
    // row C: work beside changes, coordination, signals and sparklines
    let hc = h.saturating_sub(out.len());
    if hc >= 3 {
        let wl = width * 11 / 20;
        let wr = width - wl - gap;
        let (tw, lw) = panel(m, view, '8', wl - 4, 0);
        let mut keys = vec!['h', '9', '0'];
        if hc >= 16 {
            keys.insert(1, 'k');
        }
        let parts: Vec<(String, Vec<String>)> =
            keys.iter().map(|k| panel(m, view, *k, wr - 4, 0)).collect();
        out.extend(hjoin(
            &[(boxh(&tw, &lw, wl, hc), wl), (vstack(&parts, wr, hc), wr)],
            gap,
        ));
    }
    out.truncate(h);
    out
}

/// The small page: the most important panels first, each given at least its floor of lines
/// and the least important dropped first when the page is short.
fn stacked(m: &Overview, view: &View, width: usize, h: usize) -> Vec<String> {
    const ORDER: [(char, usize); 13] = [
        ('n', 3),
        ('1', 4),
        ('b', 3),
        ('8', 4),
        ('h', 3),
        ('k', 3),
        ('7', 3),
        ('6', 0),
        ('5', 0),
        ('4', 0),
        ('9', 0),
        ('3', 0),
        ('0', 0),
    ];
    let parts: Vec<(char, String, Vec<String>)> = ORDER
        .iter()
        .map(|(k, _)| {
            let (t, ls) = panel(m, view, *k, width - 4, 3);
            (*k, t, ls)
        })
        .collect();
    let mut sizes: Vec<usize> = parts.iter().map(|(_, _, ls)| ls.len() + 2).collect();
    let mut total: usize = sizes.iter().sum();
    for i in (0..ORDER.len()).rev() {
        let floor = ORDER[i].1;
        while total > h && sizes[i] > floor + 2 {
            sizes[i] -= 1;
            total -= 1;
        }
        if total > h && floor == 0 && sizes[i] > 0 {
            total -= sizes[i];
            sizes[i] = 0;
        }
    }
    let mut out = Vec::new();
    for ((_, t, ls), size) in parts.iter().zip(sizes) {
        // a box is drawn whole or not at all
        if size >= 3 && out.len() + size <= h {
            out.extend(boxh(t, ls, width, size));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_is_its_width_and_counts_what_does_not_fit() {
        let b = boxed("[1] T", &["a".into(), "日本語".into()], 12);
        assert_eq!(b[0], "╭─ [1] T ──╮");
        assert_eq!(b[2], "│ 日本語   │");
        assert_eq!(b[3], "╰──────────╯");
        let lines: Vec<String> = (0..10).map(|i| i.to_string()).collect();
        let h = boxh("[7] GITHUB", &lines, 30, 5);
        assert_eq!(h.len(), 5);
        assert!(h[3].contains("… 8 more · key 7 shows all"), "{h:?}");
        let plain = boxh("NO KEY", &lines, 30, 4);
        assert!(plain[2].starts_with("│ … 9 more  "), "{plain:?}");
        assert!(!plain[2].contains("key"), "a title with no key names none");
        assert_eq!(
            boxh("[1] T", &["a".into()], 10, 4).len(),
            4,
            "a short body is padded"
        );
    }

    #[test]
    fn columns_join_and_stack_to_exact_sizes() {
        let a = (vec!["ab".to_string(), "cd".to_string()], 2);
        let b = (vec!["x".to_string()], 1);
        assert_eq!(hjoin(&[a, b], 1), ["ab x", "cd  "]);
        let parts = vec![
            (
                "[1] A".to_string(),
                (0..10).map(|i| i.to_string()).collect(),
            ),
            ("[2] B".to_string(), vec!["b".to_string()]),
        ];
        let s = vstack(&parts, 20, 12);
        assert_eq!(s.len(), 12);
        assert!(s.iter().all(|l| cells(l) == 20));
        assert_eq!(
            vstack(&parts, 20, 3).len(),
            3,
            "too short for both: still exact"
        );
        assert_eq!(
            vstack(&[], 20, 2),
            [" ".repeat(20), " ".repeat(20)],
            "nothing to stack: blank rows"
        );
    }

    use super::super::colour::{colourise, diff_mark, strip, Depth};
    use super::super::model::tests::overview;
    use super::super::panels::{Sort, KEYS};

    fn sized(lines: &[String], w: usize, h: usize) {
        assert_eq!(lines.len(), h);
        for l in lines {
            assert_eq!(cells(l), w, "{l:?}");
        }
    }

    #[test]
    fn every_page_is_exactly_its_size_at_every_zoom() {
        let m = overview();
        let view = View::default();
        for (w, h) in [
            (120, 40),
            (160, 45),
            (180, 43),
            (220, 60),
            (100, 30),
            (150, 30),
            (236, 58),
        ] {
            let p = page(&m, &view, w, h, None, &["next 5s".into()], None);
            sized(&p, w, h);
            let f = page(&m, &view, w, h, None, &[], Some("q quit"));
            sized(&f, w, h);
            assert!(f[h - 1].starts_with("q quit"));
        }
        for (k, _) in KEYS {
            let p = page(&m, &view, 160, 45, Some(k), &[], None);
            sized(&p, 160, 45);
            assert!(p[4].starts_with(&format!("╭─ [{k}] ")), "{}", p[4]);
        }
        let grid = page(&m, &view, 182, 43, None, &[], None).join("\n");
        for want in [
            "[n] NOW",
            "[1] MACHINES",
            "[b] BLACKBOARD",
            "[4] TRENDS",
            "[8] WORK IN FLIGHT",
            "Translate 日本語",
        ] {
            assert!(grid.contains(want), "{want}:\n{grid}");
        }
        let small = page(&m, &view, 100, 30, None, &[], None).join("\n");
        assert!(
            small.contains("[n] NOW") && !small.contains("[0] SPARKLINES"),
            "{small}"
        );
        let short = super::grid(&m, &view, 160, 20);
        assert!(
            short.len() <= 20,
            "a grid too short for its last row leaves it out"
        );
        let tall = page(&m, &view, 200, 70, None, &[], None).join("\n");
        assert!(
            tall.contains("[k] COORDINATION"),
            "a tall right column has room for it"
        );
    }

    #[test]
    fn colour_moves_nothing_on_a_whole_page() {
        let m = overview();
        let view = View {
            host: Some("alpha".into()),
            sort: Sort::Host,
        };
        for (w, h) in [(120, 40), (160, 45), (180, 43), (220, 60)] {
            for zoom in [None, Some('2'), Some('4'), Some('0')] {
                let p = page(&m, &view, w, h, zoom, &["PAUSED".into()], Some("q quit"));
                for depth in [Depth::True, Depth::Palette] {
                    let c = colourise(&p, true, depth);
                    let back: Vec<String> = c.iter().map(|l| strip(l)).collect();
                    assert_eq!(back, p, "colour moved a character at {w}x{h} {zoom:?}");
                }
            }
        }
    }

    #[test]
    fn a_transcript_marks_only_one_box_lines() {
        let m = overview();
        let p = page(&m, &View::default(), 182, 43, None, &[], None);
        let marked: Vec<&String> = p.iter().filter(|l| diff_mark(l) != ' ').collect();
        assert!(!marked.is_empty());
        for l in marked {
            assert_eq!(l.matches('│').count(), 2, "{l}");
        }
        assert!(
            p.iter().any(|l| diff_mark(l) == '-'),
            "the NOW strip's critical lines are red"
        );
    }
}
