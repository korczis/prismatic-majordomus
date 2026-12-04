//! Colour for a page of `mesh top`, added after the layout: it wraps characters in ANSI
//! codes and moves none of them, so a coloured page with its codes removed is the plain page.
//!
//! 24-bit colour where the terminal says it can (`COLORTERM=truecolor` or `24bit`), the
//! nearest of the 256 colours otherwise. Gradients run along bars and by height along charts
//! and sparklines (load and delay green to red, counts cyan to fuchsia); every panel title
//! has an accent of its own; findings are red, amber or green.
//!
//! A chat transcript carries no ANSI at all, only a ```` ```diff ```` block's red `-` and
//! green `+` lines, a whole line at a time: [`diff_mark`] marks only a line that is one box
//! wide, so that a row of several panels is never coloured by one of them.

use std::sync::OnceLock;

use regex::Regex;

use super::model::{LOAD_CRIT, LOAD_WARN, MEM_WARN};

/// An RGB colour.
pub type Rgb = (u8, u8, u8);

/// How many colours the terminal draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// 24-bit colour.
    True,
    /// The xterm 256-colour palette.
    Palette,
}

impl Depth {
    /// The depth `COLORTERM` claims.
    pub fn from_colorterm(v: Option<&str>) -> Depth {
        match v {
            Some("truecolor" | "24bit") => Depth::True,
            _ => Depth::Palette,
        }
    }
}

const RESET: &str = "\x1b[0m";
const COOL: [Rgb; 3] = [(34, 211, 238), (99, 102, 241), (217, 70, 239)];
const HEAT: [Rgb; 3] = [(52, 211, 153), (250, 204, 21), (248, 113, 113)];
const BARS: [Rgb; 2] = [(14, 165, 233), (45, 212, 191)];
const DIM: Rgb = (71, 85, 105);
const OK: Rgb = (74, 222, 128);
const WARN: Rgb = (250, 204, 21);
const CRIT: Rgb = (248, 113, 113);
const LAB: Rgb = (148, 163, 184);
const NUM: Rgb = (248, 250, 252);
const TITLE: Rgb = (56, 189, 248);
const TIME: Rgb = (125, 211, 252);
const HOST: Rgb = (196, 181, 253);
const LEVELS: &str = "▁▂▃▄▅▆▇█";

/// Each panel's accent, by key.
fn accent(key: char) -> Rgb {
    match key {
        '1' => (56, 189, 248),
        '2' => (251, 113, 133),
        '3' => (45, 212, 191),
        '4' => (167, 139, 250),
        '5' => (96, 165, 250),
        '6' => (52, 211, 153),
        '7' => (244, 114, 182),
        '8' => (251, 191, 36),
        '9' => (129, 140, 248),
        '0' => (34, 211, 238),
        'k' => (250, 204, 21),
        'n' => (251, 146, 60),
        'h' => (163, 230, 53),
        _ => (192, 132, 252),
    }
}

/// The SGR sequence that sets `c` as the foreground.
pub fn fg(c: Rgb, bold: bool, depth: Depth) -> String {
    let b = if bold { "1;" } else { "" };
    match depth {
        Depth::True => format!("\x1b[{b}38;2;{};{};{}m", c.0, c.1, c.2),
        Depth::Palette => {
            let q = |x: u8| (u16::from(x) * 5 + 127) / 255;
            format!("\x1b[{b}38;5;{}m", 16 + 36 * q(c.0) + 6 * q(c.1) + q(c.2))
        }
    }
}

/// The colour at `t` (0..1) between `stops`.
pub fn ramp(stops: &[Rgb], t: f64) -> Rgb {
    let t = t.clamp(0.0, 1.0) * (stops.len() - 1) as f64;
    let i = (t as usize).min(stops.len() - 2);
    let f = t - i as f64;
    let mix = |a: u8, b: u8| (f64::from(a) + (f64::from(b) - f64::from(a)) * f).round() as u8;
    let (a, b) = (stops[i], stops[i + 1]);
    (mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

/// How a span is painted.
#[derive(Debug, Clone, Copy)]
enum Paint {
    /// One colour.
    Fixed(Rgb, bool),
    /// A gradient along the span.
    Along(&'static [Rgb]),
    /// A gradient by each character's height (`▁` to `█`).
    Height(&'static [Rgb]),
    /// The footer's keys: dark on the title colour.
    Key,
}

fn paint(text: &str, p: Paint, depth: Depth) -> String {
    match p {
        Paint::Fixed(c, bold) => format!("{}{text}{RESET}", fg(c, bold, depth)),
        Paint::Key => format!("\x1b[1;30;48;5;81m{text}{RESET}"),
        Paint::Along(stops) => {
            let n = text.chars().count().max(2) - 1;
            let mut out: String = text
                .chars()
                .enumerate()
                .map(|(i, ch)| {
                    format!("{}{ch}", fg(ramp(stops, i as f64 / n as f64), false, depth))
                })
                .collect();
            out.push_str(RESET);
            out
        }
        Paint::Height(stops) => {
            let mut out: String = text
                .chars()
                .map(|ch| {
                    let level = LEVELS.chars().position(|l| l == ch).unwrap_or(0);
                    format!("{}{ch}", fg(ramp(stops, level as f64 / 7.0), false, depth))
                })
                .collect();
            out.push_str(RESET);
            out
        }
    }
}

/// A span to paint: its byte range, how, and its priority (lower wins where two start
/// together).
type Span = (usize, usize, Paint, u8);

struct Rules {
    gauge_pct: Regex,
    gauge_load: Regex,
    sparkline: Regex,
    column_row: Regex,
    bar: Regex,
    dots: Regex,
    frame: Regex,
    title: Regex,
    time: Regex,
    reference: Regex,
    label: Regex,
    crit: Regex,
    crit_after: [Regex; 3],
    warn: Regex,
    ok: Regex,
    info: Regex,
    tile: Regex,
    key: Regex,
}

fn rules() -> &'static Rules {
    static R: OnceLock<Rules> = OnceLock::new();
    R.get_or_init(|| {
        let re = |p: &str| Regex::new(p).expect("the colour rules are valid expressions");
        Rules {
            gauge_pct: re(r"([█▉▊▋▌▍▎▏]+)·* +(\d+)%"),
            gauge_load: re(r"([█▉▊▋▌▍▎▏]+)·* +([\d.]+)/(\d+)"),
            sparkline: re(r"[▁▂▃▄▅▆▇█]{3,}"),
            column_row: re(r"┤([ ·▁▂▃▄▅▆▇█]+)"),
            bar: re(r"[█▉▊▋▌▍▎▏]+"),
            dots: re(r"·{2,}"),
            frame: re(r"[╭╮╰╯│─╔╗╚╝║═┤]+"),
            title: re(r"\[(\w)\] [^─]+? ─"),
            time: re(r"\b(?P<p>\d\d:\d\d) "),
            reference: re(r"#\d{3,5}\b|\bI\d{4}\b"),
            label: re(r"│ (?P<p>landed|PRs|CI queue|people|review|handover|master|open PRs)\b"),
            crit: re(r"■ CRIT(?:ICAL)?|!\d+G|✗\S*|STALE \S+|collector \S+|mesh DOWN"),
            crit_after: [
                re(r" (?P<p>○) "),
                re(r"\d\d:\d\d (?P<p>[!»])"),
                re(r"│ (?P<p>! )"),
            ],
            warn: re(r"▲ (?:WARN|DEGRADED)|★|PAUSED|host=\S+|│ (?P<p>~ )"),
            ok: re(r"● (?:HEALTHY|all clear)|✓\S*| (?P<p>●) "),
            info: re(r"· info"),
            tile: re(r"([A-Za-z/]+) (\S+)( │|\s*║)"),
            key: re(r"(\S+) [a-z?]"),
        }
    })
}

fn level(v: f64, warn: f64, crit: f64) -> Rgb {
    if v >= crit {
        CRIT
    } else if v >= warn {
        WARN
    } else {
        OK
    }
}

/// One line coloured; `head` marks the header's two text lines.
pub fn colour_line(line: &str, head: bool, depth: Depth) -> String {
    let r = rules();
    let mut spans: Vec<Span> = Vec::new();
    for c in r.gauge_pct.captures_iter(line) {
        let pct: f64 = c[2].parse().unwrap_or(0.0);
        let g = c.get(1).expect("group 1 is in every match");
        let colour = level(pct, 75.0, MEM_WARN);
        spans.push((g.start(), g.end(), Paint::Fixed(colour, false), 0));
    }
    for c in r.gauge_load.captures_iter(line) {
        let load: f64 = c[2].parse().unwrap_or(0.0);
        let cores: f64 = c[3].parse().unwrap_or(1.0);
        let g = c.get(1).expect("group 1 is in every match");
        let colour = level(load / cores.max(1.0), LOAD_WARN, LOAD_CRIT);
        spans.push((g.start(), g.end(), Paint::Fixed(colour, false), 0));
    }
    let inner = line.trim_start_matches(['│', ' ']);
    let hot = inner.starts_with("load ") || inner.starts_with("rtt ");
    for m in r.sparkline.find_iter(line) {
        if m.as_str().chars().any(|c| c != '█') {
            let stops: &'static [Rgb] = if hot { &HEAT } else { &COOL };
            spans.push((m.start(), m.end(), Paint::Height(stops), 5));
        }
    }
    for c in r.column_row.captures_iter(line) {
        let g = c.get(1).expect("group 1 is in every match");
        spans.push((g.start(), g.end(), Paint::Height(&COOL), 2));
    }
    for (re, p) in [
        (&r.bar, Paint::Along(&BARS)),
        (&r.dots, Paint::Fixed(DIM, false)),
        (&r.frame, Paint::Fixed(DIM, false)),
    ] {
        spans.extend(re.find_iter(line).map(|m| (m.start(), m.end(), p, 10)));
    }
    for c in r.title.captures_iter(line) {
        let all = c.get(0).expect("the whole match");
        let key = c[1].chars().next().unwrap_or('1');
        spans.push((
            all.start(),
            all.end() - " ─".len(),
            Paint::Fixed(accent(key), true),
            10,
        ));
    }
    // a rule that stands in for a look-behind or a look-ahead paints its group `p` only
    let mut group = |re: &Regex, p: Paint| {
        for c in re.captures_iter(line) {
            let g = c
                .name("p")
                .unwrap_or_else(|| c.get(0).expect("the whole match"));
            spans.push((g.start(), g.end(), p, 10));
        }
    };
    group(&r.time, Paint::Fixed(TIME, false));
    group(&r.reference, Paint::Fixed(HOST, false));
    group(&r.label, Paint::Fixed(LAB, false));
    group(&r.crit, Paint::Fixed(CRIT, true));
    for re in &r.crit_after {
        group(re, Paint::Fixed(CRIT, true));
    }
    group(&r.warn, Paint::Fixed(WARN, false));
    group(&r.ok, Paint::Fixed(OK, false));
    group(&r.info, Paint::Fixed(LAB, false));
    if head {
        if let Some(at) = line.find("◆ MAJORDOMUS MESH MONITOR") {
            spans.push((
                at,
                at + "◆ MAJORDOMUS MESH MONITOR".len(),
                Paint::Fixed(TITLE, true),
                10,
            ));
        }
        for c in r.tile.captures_iter(line) {
            let (k, v) = (c.get(1).expect("group 1"), c.get(2).expect("group 2"));
            spans.push((k.start(), k.end(), Paint::Fixed(LAB, false), 10));
            spans.push((v.start(), v.end(), Paint::Fixed(NUM, true), 10));
        }
    }
    apply(line, spans, depth)
}

fn apply(text: &str, spans: Vec<Span>, depth: Depth) -> String {
    // by start, then priority, then the order the rules were applied in
    let spans: std::collections::BTreeMap<(usize, u8, usize), (usize, Paint)> = spans
        .into_iter()
        .enumerate()
        .map(|(i, (s, e, p, prio))| ((s, prio, i), (e, p)))
        .collect();
    let mut out = String::with_capacity(text.len() * 2);
    let mut pos = 0;
    for ((s, _, _), (e, p)) in spans {
        if s < pos || s >= e {
            continue;
        }
        out.push_str(&text[pos..s]);
        out.push_str(&paint(&text[s..e], p, depth));
        pos = e;
    }
    out.push_str(&text[pos..]);
    out
}

/// A whole page coloured: the header's lines (the second and third) get its tiles, and the
/// footer, when there is one, its keys.
pub fn colourise(lines: &[String], footer: bool, depth: Depth) -> Vec<String> {
    let last = lines.len().saturating_sub(1);
    lines
        .iter()
        .enumerate()
        .map(|(i, l)| {
            if footer && i == last {
                let spans = rules()
                    .key
                    .captures_iter(l)
                    .map(|c| {
                        let g = c.get(1).expect("group 1");
                        (g.start(), g.end(), Paint::Key, 0)
                    })
                    .collect();
                apply(l, spans, depth)
            } else {
                colour_line(l, i == 1 || i == 2, depth)
            }
        })
        .collect()
}

/// The ANSI codes of a coloured line taken out again.
pub fn strip(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\x1b' {
            for c in chars.by_ref() {
                if c.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The mark a line of a ```` ```diff ```` block carries: `-` (red) for a one-box line that is
/// critical or a failure, `+` (green) for one that is only good news, a blank otherwise.
pub fn diff_mark(line: &str) -> char {
    if !line.starts_with('│') || line.matches('│').count() != 2 {
        return ' ';
    }
    let body = line.trim_matches('│').trim();
    let stamped = |sign: &str| {
        let b = body.as_bytes();
        b.len() > 8
            && b[..5].iter().enumerate().all(|(i, c)| {
                if i == 2 {
                    *c == b':'
                } else {
                    c.is_ascii_digit()
                }
            })
            && body[5..].starts_with(sign)
    };
    if body.starts_with("■ CRIT") || stamped(" - ") {
        '-'
    } else if body.starts_with("● all clear") || stamped(" + ") {
        '+'
    } else {
        ' '
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_moves_no_character_at_either_depth() {
        let lines = [
            "╭─ [1] MACHINES  ★ this one ─────╮",
            "│ ★ alpha  ████···· 25.0/8   ███···  94%   !5G │",
            "│ load bravo       ▁▂▃▄▅▆▇█  25.0 │",
            "│ rtt  bravo       ▁▂▃█  40ms │",
            "│ claims held       ▂▄█  8 │",
            "│    8 ┤  · ▁▃█ │",
            "│ ■ CRIT  ci     master failed: ci (run 7, 2h ago) │",
            "│ ▲ WARN  memory bravo: 94% used │",
            "│ ● all clear │",
            "│ 12:00 + master moved to abc #1234 I4993 │",
            "│ 12:01 ! github run_failed ✗ci ✓docs │",
            "│ ! alpha  codex │",
            "│ ~ alpha  codex │",
            "│ landed   3 in 24 h │",
            "│ · info  stale │",
            "│ rendezvous ● udp ○ x │",
            "│ STALE 3m collector boom mesh DOWN PAUSED host=alpha │",
        ];
        for depth in [Depth::True, Depth::Palette] {
            for l in lines {
                let c = colour_line(l, false, depth);
                assert!(c.contains('\x1b'), "{l} was not coloured");
                assert_eq!(strip(&c), l, "colour moved a character of {l}");
            }
        }
        let head = "║ ◆ MAJORDOMUS MESH MONITOR │ MACHINES 5 │ PRs 3   ║";
        let c = colour_line(head, true, Depth::True);
        assert_eq!(strip(&c), head);
        assert!(
            c.contains("\x1b[1;38;2;248;250;252m5"),
            "a tile's number is bright"
        );
        let page = vec![
            "║ a ║".to_string(),
            head.to_string(),
            "q quit  ? help".to_string(),
        ];
        let painted = colourise(&page, true, Depth::Palette);
        assert!(
            painted[2].contains("\x1b[1;30;48;5;81mq"),
            "{:?}",
            painted[2]
        );
        assert_eq!(strip(&painted[2]), page[2]);
    }

    #[test]
    fn depths_ramps_and_levels() {
        assert_eq!(Depth::from_colorterm(Some("truecolor")), Depth::True);
        assert_eq!(Depth::from_colorterm(Some("24bit")), Depth::True);
        assert_eq!(Depth::from_colorterm(None), Depth::Palette);
        assert_eq!(fg((255, 0, 0), true, Depth::Palette), "\x1b[1;38;5;196m");
        assert_eq!(fg((1, 2, 3), false, Depth::True), "\x1b[38;2;1;2;3m");
        assert_eq!(ramp(&HEAT, 0.0), HEAT[0]);
        assert_eq!(ramp(&HEAT, 1.0), HEAT[2]);
        assert_eq!(ramp(&BARS, 0.5), (30, 189, 212));
        assert_eq!(level(3.0, 1.2, 2.5), CRIT);
        assert_eq!(level(2.0, 1.2, 2.5), WARN);
        assert_eq!(level(1.0, 1.2, 2.5), OK);
        for key in "1234567890knhb".chars() {
            let _ = accent(key);
        }
        assert_ne!(accent('n'), accent('b'));
    }

    #[test]
    fn only_a_one_box_line_is_marked_for_a_transcript() {
        assert_eq!(diff_mark("│ ■ CRIT  ci master failed │"), '-');
        assert_eq!(diff_mark("│ 12:00 - CI ci FAILED on x │"), '-');
        assert_eq!(diff_mark("│ ● all clear: nothing critical │"), '+');
        assert_eq!(diff_mark("│ 12:00 + master moved │"), '+');
        assert_eq!(diff_mark("│ 12:00 · PR #1 opened │"), ' ');
        assert_eq!(
            diff_mark("│ ■ CRIT │ │ alpha │"),
            ' ',
            "a row of panels stays plain"
        );
        assert_eq!(diff_mark("║ ■ CRITICAL ║"), ' ');
        assert_eq!(diff_mark("│ ab:cd + x │"), ' ');
    }
}
