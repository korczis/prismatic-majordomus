//! The meaning of a panel's text, as styles: which characters of a line are a gauge, a
//! sparkline, a finding, a time or a reference, and the [`Role`] or gradient each takes.
//!
//! A panel writes plain text measured in terminal cells ([`super::draw`]); this module reads
//! the drawing vocabulary of that text (block glyphs, severity marks, `HH:MM` stamps,
//! `#1234` and `I1234`) and turns a line into styled spans for the ratatui buffer. A style is
//! a property of a cell, so it moves no character, and every colour is the [`Theme`]'s, so no
//! colour is named here. A panel that produces a `ViewSpec` with styles of its own (I5044)
//! does not pass through here.

use std::sync::OnceLock;

use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use regex::Regex;

use super::model::{LOAD_CRIT, LOAD_WARN, MEM_WARN};
use super::theme::{Role, Theme};

/// The eight heights of a sparkline, lowest first.
const LEVELS: &str = "▁▂▃▄▅▆▇█";

/// How a span is painted.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Paint {
    /// One role, bold or not.
    Fixed(Role, bool),
    /// The heat gradient at a fixed point (a gauge's level).
    Level(f64),
    /// The cool gradient along the span (a bar).
    Along,
    /// A gradient by each character's height: heat when `true`, cool otherwise.
    Height(bool),
    /// A key of the footer: dark on the accent.
    Key,
}

/// A span to paint: its byte range, how, and its priority (lower wins where two start
/// together).
type Mark = (usize, usize, Paint, u8);

struct Rules {
    gauge_pct: Regex,
    gauge_load: Regex,
    sparkline: Regex,
    column_row: Regex,
    bar: Regex,
    dots: Regex,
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
        let re = |p: &str| Regex::new(p).expect("the style rules are valid expressions");
        Rules {
            gauge_pct: re(r"([█▉▊▋▌▍▎▏]+)·* +(\d+)%"),
            gauge_load: re(r"([█▉▊▋▌▍▎▏]+)·* +([\d.]+)/(\d+)"),
            sparkline: re(r"[▁▂▃▄▅▆▇█]{3,}"),
            column_row: re(r"┤([ ·▁▂▃▄▅▆▇█]+)"),
            bar: re(r"[█▉▊▋▌▍▎▏]+"),
            dots: re(r"·{2,}"),
            time: re(r"\b(?P<p>\d\d:\d\d) "),
            reference: re(r"#\d{3,5}\b|\bI\d{4}\b"),
            label: re(r"^(?P<p>landed|PRs|CI queue|people|review|handover|master|open PRs)\b"),
            crit: re(r"■ CRIT(?:ICAL)?|!\d+G|✗\S*|STALE \S+|collector \S+|mesh DOWN"),
            crit_after: [
                re(r" (?P<p>○) "),
                re(r"\d\d:\d\d (?P<p>[!»])"),
                re(r"^(?P<p>! )"),
            ],
            warn: re(r"▲ (?:WARN|DEGRADED)|★|PAUSED|host=\S+|^(?P<p>~ )"),
            ok: re(r"● (?:HEALTHY|all clear)|✓\S*| (?P<p>●) "),
            info: re(r"· info"),
            tile: re(r"([A-Za-z/]+) (\S+)( │|\s*$)"),
            key: re(r"(\S+) [a-z?]"),
        }
    })
}

/// The heat level of `v` against its warning and critical thresholds: 0, ½ or 1.
fn level(v: f64, warn: f64, crit: f64) -> f64 {
    if v >= crit {
        1.0
    } else if v >= warn {
        0.5
    } else {
        0.0
    }
}

/// The marks of one panel line.
fn marks(line: &str) -> Vec<Mark> {
    let r = rules();
    let mut spans: Vec<Mark> = Vec::new();
    for c in r.gauge_pct.captures_iter(line) {
        let pct: f64 = c[2].parse().unwrap_or(0.0);
        let g = c.get(1).expect("group 1 is in every match");
        spans.push((
            g.start(),
            g.end(),
            Paint::Level(level(pct, 75.0, MEM_WARN)),
            0,
        ));
    }
    for c in r.gauge_load.captures_iter(line) {
        let load: f64 = c[2].parse().unwrap_or(0.0);
        let cores: f64 = c[3].parse().unwrap_or(1.0);
        let g = c.get(1).expect("group 1 is in every match");
        let at = level(load / cores.max(1.0), LOAD_WARN, LOAD_CRIT);
        spans.push((g.start(), g.end(), Paint::Level(at), 0));
    }
    let hot = line.starts_with("load ") || line.starts_with("rtt ");
    for m in r.sparkline.find_iter(line) {
        if m.as_str().chars().any(|c| c != '█') {
            spans.push((m.start(), m.end(), Paint::Height(hot), 5));
        }
    }
    for c in r.column_row.captures_iter(line) {
        let g = c.get(1).expect("group 1 is in every match");
        spans.push((g.start(), g.end(), Paint::Height(false), 2));
    }
    spans.extend(
        r.bar
            .find_iter(line)
            .map(|m| (m.start(), m.end(), Paint::Along, 10)),
    );
    spans.extend(
        r.dots
            .find_iter(line)
            .map(|m| (m.start(), m.end(), Paint::Fixed(Role::Line, false), 10)),
    );
    // a rule that stands in for a look-behind or a look-ahead paints its group `p` only
    let mut group = |re: &Regex, p: Paint| {
        for c in re.captures_iter(line) {
            let g = c
                .name("p")
                .unwrap_or_else(|| c.get(0).expect("the whole match"));
            spans.push((g.start(), g.end(), p, 10));
        }
    };
    group(&r.time, Paint::Fixed(Role::Info, false));
    group(&r.reference, Paint::Fixed(Role::Tone(1), false));
    group(&r.label, Paint::Fixed(Role::Muted, false));
    group(&r.crit, Paint::Fixed(Role::Bad, true));
    for re in &r.crit_after {
        group(re, Paint::Fixed(Role::Bad, true));
    }
    group(&r.warn, Paint::Fixed(Role::Warn, false));
    group(&r.ok, Paint::Fixed(Role::Ok, false));
    group(&r.info, Paint::Fixed(Role::Muted, false));
    spans
}

/// The marks of a header line: the monitor's name and each tile's label and number.
fn header_marks(line: &str) -> Vec<Mark> {
    let mut spans = marks(line);
    const NAME: &str = "◆ MAJORDOMUS MESH MONITOR";
    if let Some(at) = line.find(NAME) {
        spans.push((at, at + NAME.len(), Paint::Fixed(Role::Accent, true), 10));
    }
    for c in rules().tile.captures_iter(line) {
        let (k, v) = (c.get(1).expect("group 1"), c.get(2).expect("group 2"));
        spans.push((k.start(), k.end(), Paint::Fixed(Role::Muted, false), 10));
        spans.push((v.start(), v.end(), Paint::Fixed(Role::Fg, true), 10));
    }
    spans
}

/// The style one character of a painted span takes.
fn style_of(p: Paint, ch: char, i: usize, n: usize, theme: &Theme) -> Style {
    let fg =
        |c: Option<ratatui::style::Color>| c.map_or(Style::default(), |c| Style::default().fg(c));
    match p {
        Paint::Fixed(role, bold) => theme.style(role, bold),
        Paint::Level(t) => fg(theme.heat(t)),
        Paint::Along => fg(theme.cool(i as f64 / n.max(2).saturating_sub(1) as f64)),
        Paint::Height(hot) => {
            let h = LEVELS.chars().position(|l| l == ch).unwrap_or(0) as f64 / 7.0;
            fg(if hot { theme.heat(h) } else { theme.cool(h) })
        }
        Paint::Key => {
            let mut s = Style::default().add_modifier(Modifier::BOLD | Modifier::REVERSED);
            if let Some(c) = theme.colour(Role::Accent) {
                s = s.fg(c);
            }
            s
        }
    }
}

/// `line` as styled spans, from its `marks`.
fn apply(line: &str, marks: Vec<Mark>, theme: &Theme) -> Line<'static> {
    // by start, then priority, then the order the rules were applied in
    let marks: std::collections::BTreeMap<(usize, u8, usize), (usize, Paint)> = marks
        .into_iter()
        .enumerate()
        .map(|(i, (s, e, p, prio))| ((s, prio, i), (e, p)))
        .collect();
    let mut out: Vec<Span<'static>> = Vec::new();
    let mut pos = 0;
    for ((s, _, _), (e, p)) in marks {
        if s < pos || s >= e {
            continue;
        }
        if s > pos {
            out.push(Span::raw(line[pos..s].to_string()));
        }
        let text = &line[s..e];
        match p {
            Paint::Along | Paint::Height(_) => {
                let n = text.chars().count();
                out.extend(
                    text.chars()
                        .enumerate()
                        .map(|(i, ch)| Span::styled(ch.to_string(), style_of(p, ch, i, n, theme))),
                );
            }
            _ => out.push(Span::styled(
                text.to_string(),
                style_of(p, ' ', 0, 1, theme),
            )),
        }
        pos = e;
    }
    if pos < line.len() {
        out.push(Span::raw(line[pos..].to_string()));
    }
    Line::from(out)
}

/// A panel's line, styled.
pub fn line(text: &str, theme: &Theme) -> Line<'static> {
    apply(text, marks(text), theme)
}

/// A header line, styled: its tiles' labels quiet and their numbers bright.
pub fn header(text: &str, theme: &Theme) -> Line<'static> {
    apply(text, header_marks(text), theme)
}

/// The footer, its keys standing out.
pub fn footer(text: &str, theme: &Theme) -> Line<'static> {
    let marks = rules()
        .key
        .captures_iter(text)
        .map(|c| {
            let g = c.get(1).expect("group 1");
            (g.start(), g.end(), Paint::Key, 0)
        })
        .collect();
    apply(text, marks, theme)
}

#[cfg(test)]
mod tests {
    use super::super::theme::Depth;
    use super::*;

    fn plain(l: &Line<'_>) -> String {
        l.spans.iter().map(|s| s.content.as_ref()).collect()
    }

    #[test]
    fn a_style_moves_no_character_at_any_depth() {
        let lines = [
            "★ alpha  ████···· 25.0/8   ███···  94%   !5G",
            "load bravo       ▁▂▃▄▅▆▇█  25.0",
            "rtt  bravo       ▁▂▃█  40ms",
            "claims held       ▂▄█  8",
            "   8 ┤  · ▁▃█",
            "■ CRIT  ci     master failed: ci (run 7, 2h ago)",
            "▲ WARN  memory bravo: 94% used",
            "● all clear",
            "12:00 + master moved to abc #1234 I4993",
            "12:01 ! github run_failed ✗ci ✓docs",
            "! alpha  codex",
            "~ alpha  codex",
            "landed   3 in 24 h",
            "· info  stale",
            "rendezvous ● udp ○ x",
            "STALE 3m collector boom mesh DOWN PAUSED host=alpha",
            "████ 10%  ██ 1.0/8",
        ];
        for depth in [Depth::True, Depth::Ansi256, Depth::Ansi16, Depth::None] {
            let theme = Theme::new(depth);
            for l in lines {
                let styled = line(l, &theme);
                assert_eq!(plain(&styled), l, "a style moved a character of {l}");
                if depth != Depth::None {
                    assert!(
                        styled.spans.iter().any(|s| s.style.fg.is_some()),
                        "{l} was not coloured at {depth:?}"
                    );
                }
            }
            let head = " ◆ MAJORDOMUS MESH MONITOR │ MACHINES 5 │ PRs 3";
            let h = header(head, &theme);
            assert_eq!(plain(&h), head);
            let f = footer("q quit  ? help", &theme);
            assert_eq!(plain(&f), "q quit  ? help");
            assert!(f.spans[0].style.add_modifier.contains(Modifier::REVERSED));
        }
    }

    #[test]
    fn a_finding_takes_its_severity_and_a_tile_its_weight() {
        let theme = Theme::new(Depth::Ansi16);
        let crit = line("■ CRIT  ci failed", &theme);
        assert_eq!(crit.spans[0].style, theme.style(Role::Bad, true));
        let warn = line("▲ WARN  disk", &theme);
        assert_eq!(warn.spans[0].style, theme.style(Role::Warn, false));
        let ok = line("● all clear", &theme);
        assert_eq!(ok.spans[0].style, theme.style(Role::Ok, false));
        let h = header(" ◆ MAJORDOMUS MESH MONITOR │ MACHINES 5 │ PRs 3", &theme);
        let five = h
            .spans
            .iter()
            .find(|s| s.content == "5")
            .expect("the tile's number");
        assert!(five.style.add_modifier.contains(Modifier::BOLD));
        assert_eq!(level(3.0, 1.2, 2.5), 1.0);
        assert_eq!(level(2.0, 1.2, 2.5), 0.5);
        assert_eq!(level(1.0, 1.2, 2.5), 0.0);
    }
}
