//! One renderer for every way `mesh top` is shown (ADR 0245): a page is a ratatui
//! [`Buffer`]. The watching screen flushes it through the terminal backend; a transcript
//! prints the same buffer as plain lines ([`plain`]), as SGR runs ([`ansi`]) or marked for a
//! ```` ```diff ```` block ([`diff_mark`]). A style is a property of a cell, so colour never
//! moves a character.
//!
//! A screen is a composition of [`Component`]s. Each panel of the registry
//! ([`super::spec::PANELS`]) is a [`PanelBox`]: its content is the panel's lines
//! ([`super::panels::panel`]) styled by meaning ([`super::style`]), set in a rounded box with
//! its key in the title. The overview screen keeps the tuned grid of every panel (wide at
//! 150 × 28 and more, stacked below); the other screens set their panels in three columns
//! from 160 cells, two from 100 and one below.

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, BorderType, Paragraph, Tabs, Widget};

use super::draw::{cells, clip, fit};
use super::model::{Overview, Severity};
use super::panels::{header_lines, panel, View};
use super::spec::{self, SCREENS};
use super::style;
use super::theme::{Role, Theme};

/// The smallest screen the watching page draws on; below it, it says so.
pub const MIN: (u16, u16) = (60, 20);

/// What one page shows, apart from the model.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Page {
    /// The screen of [`SCREENS`] shown.
    pub screen: usize,
    /// The panel zoomed to the whole body.
    pub zoom: Option<char>,
    /// Whether the help is shown instead of the body.
    pub help: bool,
    /// WORK's filter and order.
    pub view: View,
    /// The words the header carries after the time (PAUSED, STALE, the filter).
    pub tags: Vec<String>,
    /// Whether the page has the tab bar (the watching screen) or not (a transcript).
    pub tabs: bool,
    /// Whether the page ends with the footer of keys.
    pub footer: bool,
}

/// What a component draws with.
pub struct Cx<'a> {
    /// The model.
    pub m: &'a Overview,
    /// WORK's filter and order.
    pub view: &'a View,
    /// The colours.
    pub theme: &'a Theme,
}

/// A part of a screen: it draws itself into an area of the buffer from the model, and may
/// answer an input. The panels and the tab bar are components; a screen is a list of them
/// with their areas.
pub trait Component {
    /// Draw into `area`.
    fn render(&self, cx: &Cx<'_>, area: Rect, buf: &mut Buffer);
}

/// A panel of the registry in its box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelBox {
    /// The panel's key.
    pub key: char,
    /// The rows a chart or a strip of the panel may take.
    pub rows: usize,
}

impl Component for PanelBox {
    fn render(&self, cx: &Cx<'_>, area: Rect, buf: &mut Buffer) {
        let iw = usize::from(area.width).saturating_sub(4);
        let (title, lines) = panel(cx.m, cx.view, self.key, iw, self.rows);
        draw_box(&title, &lines, area, buf, cx.theme, tone_of(self.key));
    }
}

/// The tone of a panel: its index in the registry.
fn tone_of(key: char) -> usize {
    spec::PANELS.iter().position(|p| p.key == key).unwrap_or(0)
}

/// A box of `area` around `lines`, its title in the top edge after `─ `; what does not fit is
/// counted on its last line, with the key that shows it all.
pub fn draw_box(
    title: &str,
    lines: &[String],
    area: Rect,
    buf: &mut Buffer,
    theme: &Theme,
    tone: usize,
) {
    let width = usize::from(area.width);
    if width < 4 || area.height < 2 {
        return;
    }
    let title = clip(title, width.saturating_sub(6));
    let line = theme.style(Role::Line, false);
    Block::bordered()
        .border_type(BorderType::Rounded)
        .border_style(line)
        .title(Line::from(vec![
            Span::styled("─ ", line),
            Span::styled(title.clone(), theme.style(theme.tone(tone), true)),
            Span::styled(" ", line),
        ]))
        .render(area, buf);
    let inner = usize::from(area.height) - 2;
    let iw = width - 4;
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
        body[inner - 1] = more;
    }
    for (i, l) in body.iter().enumerate() {
        let styled = style::line(&fit(&clip(l, iw), iw), theme);
        buf.set_line(area.x + 2, area.y + 1 + i as u16, &styled, iw as u16);
    }
}

/// Component `c` in `r`, clipped to `clip_to`; not drawn when too small to be a box.
fn place(cx: &Cx<'_>, c: &dyn Component, r: Rect, clip_to: Rect, buf: &mut Buffer) {
    let r = r.intersection(clip_to);
    if r.height >= 2 && r.width >= 4 {
        c.render(cx, r, buf);
    }
}

/// The header: a double frame around the verdict line and the tiles.
fn header(cx: &Cx<'_>, tags: &[String], area: Rect, buf: &mut Buffer) {
    let inner = usize::from(area.width).saturating_sub(2);
    let [l1, l2] = header_lines(cx.m, inner, tags);
    Block::bordered()
        .border_type(BorderType::Double)
        .border_style(cx.theme.style(Role::Line, false))
        .render(area, buf);
    // a page of one or two rows (`--height 1`) has no room for both lines
    for (y, l) in (1..area.height).zip([l1, l2]) {
        let line = style::header(&l, cx.theme);
        buf.set_line(area.x + 1, area.y + y, &line, inner as u16);
    }
}

/// The tab bar: one tab per screen with its badge, the shown one highlighted.
pub struct TabBar {
    /// The screen shown.
    pub selected: usize,
}

impl Component for TabBar {
    fn render(&self, cx: &Cx<'_>, area: Rect, buf: &mut Buffer) {
        let titles: Vec<Line<'static>> = SCREENS
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let (count, sev) = spec::badge(i, cx.m);
                let role = match sev {
                    Severity::Critical => Role::Bad,
                    Severity::Warning => Role::Warn,
                    Severity::Info => Role::Ok,
                };
                Line::from(vec![
                    Span::raw(format!("F{} {} ", i + 1, s.title)),
                    Span::styled(count, cx.theme.style(role, true)),
                ])
            })
            .collect();
        Tabs::new(titles)
            .select(self.selected)
            .style(cx.theme.style(Role::Muted, false))
            .highlight_style(
                cx.theme
                    .style(Role::Accent, true)
                    .add_modifier(Modifier::REVERSED),
            )
            .divider(Span::styled("│", cx.theme.style(Role::Line, false)))
            .render(area, buf);
    }
}

/// The columns of a tab bar's tabs, for a click: the screen whose tab covers column `x`.
pub fn tab_at(m: &Overview, x: u16) -> Option<usize> {
    // Tabs pads each title by one cell on either side and divides them by one cell
    let mut at = 0u16;
    for (i, s) in SCREENS.iter().enumerate() {
        let (count, _) = spec::badge(i, m);
        let w = cells(&format!("F{} {} {count}", i + 1, s.title)) as u16 + 2;
        if x >= at && x < at + w {
            return Some(i);
        }
        at += w + 1;
    }
    None
}

/// The page of `w` × `h` cells.
pub fn page(m: &Overview, p: &Page, theme: &Theme, w: u16, h: u16) -> Buffer {
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    render(m, p, theme, area, &mut buf);
    buf
}

/// Draw the page into `area` of `buf`.
pub fn render(m: &Overview, p: &Page, theme: &Theme, area: Rect, buf: &mut Buffer) {
    let cx = Cx {
        m,
        view: &p.view,
        theme,
    };
    let head = area.height.min(4);
    header(
        &cx,
        &p.tags,
        Rect::new(area.x, area.y, area.width, head),
        buf,
    );
    let mut top = area.y + head;
    if p.tabs && area.height > top + 1 {
        TabBar { selected: p.screen }.render(&cx, Rect::new(area.x, top, area.width, 1), buf);
        top += 1;
    }
    let foot = u16::from(p.footer);
    let body = Rect::new(
        area.x,
        top,
        area.width,
        (area.y + area.height).saturating_sub(top + foot),
    );
    if p.help {
        let help = spec::help();
        let hh = (help.len() as u16 + 2).min(body.height);
        draw_box(
            "[?] HELP",
            &help,
            Rect::new(body.x, body.y, body.width, hh),
            buf,
            theme,
            0,
        );
    } else if let Some(k) = p.zoom {
        PanelBox { key: k, rows: 6 }.render(&cx, body, buf);
    } else if let Some(keys) = SCREENS
        .get(p.screen)
        .map(|s| s.panels)
        .filter(|k| !k.is_empty())
    {
        columns(&cx, keys, body, buf);
    } else if body.width >= 150 && body.height >= 28 {
        grid(&cx, body, buf);
    } else {
        stacked(&cx, body, buf);
    }
    if p.footer && area.height > 0 {
        let y = area.y + area.height - 1;
        let f = fit(
            &clip(&spec::footer(), usize::from(area.width)),
            usize::from(area.width),
        );
        buf.set_line(area.x, y, &style::footer(&f, theme), area.width);
    }
}

/// The wide overview: the NOW strip, machines beside the blackboard, four columns, and work
/// beside a stack of the rest, automation among them when the page is tall enough.
fn grid(cx: &Cx<'_>, body: Rect, buf: &mut Buffer) {
    let (x0, mut y) = (body.x, body.y);
    let width = usize::from(body.width);
    let h = usize::from(body.height);
    let gap = 1usize;
    let (_, ln) = panel(cx.m, cx.view, 'n', width - 4, 6);
    let hn = (ln.len() + 2).min(8) as u16;
    place(
        cx,
        &PanelBox { key: 'n', rows: 6 },
        Rect::new(x0, y, body.width, hn),
        body,
        buf,
    );
    y += hn;
    // row A: machines beside the blackboard, the taller of the two deciding the height
    let (_, wide) = panel(cx.m, cx.view, '1', 200, 0);
    let wa = (width - 46)
        .min(wide.first().map_or(0, |l| cells(l)) + 4)
        .max(10);
    let (_, lm) = panel(cx.m, cx.view, '1', wa - 4, 0);
    let wb = width - wa - gap;
    let (_, lb) = panel(cx.m, cx.view, 'b', wb - 4, 0);
    let used = usize::from(y - body.y);
    let ha = (lm.len().max(lb.len()) + 2).min(6.max(h.saturating_sub(used) / 2)) as u16;
    place(
        cx,
        &PanelBox { key: '1', rows: 0 },
        Rect::new(x0, y, wa as u16, ha),
        body,
        buf,
    );
    place(
        cx,
        &PanelBox { key: 'b', rows: 0 },
        Rect::new(x0 + (wa + gap) as u16, y, wb as u16, ha),
        body,
        buf,
    );
    y += ha;
    // row B: trends, sessions, cooperation, github
    let rest = h.saturating_sub(usize::from(y - body.y));
    let hb = (rest / 2).clamp(9, 14);
    let c = (width - 3 * gap) / 4;
    let ws = [c, c, c, width - 3 * gap - 3 * c];
    let ch = (hb.saturating_sub(6) / 2).max(1);
    let mut x = x0;
    for (k, w) in ['4', '5', '6', '7'].into_iter().zip(ws) {
        place(
            cx,
            &PanelBox { key: k, rows: ch },
            Rect::new(x, y, w as u16, hb as u16),
            body,
            buf,
        );
        x += (w + gap) as u16;
    }
    y += hb as u16;
    // row C: work beside changes, coordination, signals and sparklines
    let hc = usize::from((body.y + body.height).saturating_sub(y));
    if hc >= 3 {
        let wl = width * 11 / 20;
        let wr = width - wl - gap;
        place(
            cx,
            &PanelBox { key: '8', rows: 0 },
            Rect::new(x0, y, wl as u16, hc as u16),
            body,
            buf,
        );
        let mut keys = vec!['h', '9', '0'];
        if hc >= 16 {
            keys.insert(1, 'k');
        }
        if hc >= 20 {
            keys.insert(keys.len() - 2, 'a');
        }
        let right = Rect::new(x0 + (wl + gap) as u16, y, wr as u16, hc as u16);
        vstack(cx, &keys, right, buf);
    }
}

/// Boxes stacked in one column of exactly the area's rows, sharing the rows out one at a
/// time: a box that overflows keeps at least two lines; the last takes what is left.
fn vstack(cx: &Cx<'_>, keys: &[char], area: Rect, buf: &mut Buffer) {
    let iw = usize::from(area.width).saturating_sub(4);
    let need: Vec<usize> = keys
        .iter()
        .map(|k| panel(cx.m, cx.view, *k, iw, 0).1.len() + 2)
        .collect();
    let mut alloc: Vec<usize> = need.iter().map(|n| (*n).min(4)).collect();
    let mut spare = usize::from(area.height).saturating_sub(alloc.iter().sum());
    while spare > 0 && alloc.iter().zip(&need).any(|(a, n)| a < n) {
        for i in 0..keys.len() {
            if spare > 0 && alloc[i] < need[i] {
                alloc[i] += 1;
                spare -= 1;
            }
        }
    }
    if let Some(last) = alloc.last_mut() {
        *last += spare;
    }
    let mut y = area.y;
    for (k, a) in keys.iter().zip(alloc) {
        place(
            cx,
            &PanelBox { key: *k, rows: 0 },
            Rect::new(area.x, y, area.width, a as u16),
            area,
            buf,
        );
        y = y.saturating_add(a as u16);
    }
}

/// The small overview: the most important panels first, each given at least its floor of
/// lines and the least important dropped first when the page is short.
fn stacked(cx: &Cx<'_>, body: Rect, buf: &mut Buffer) {
    const ORDER: [(char, usize); 14] = [
        ('n', 3),
        ('1', 4),
        ('b', 3),
        ('8', 4),
        ('h', 3),
        ('k', 3),
        ('7', 3),
        ('a', 0),
        ('6', 0),
        ('5', 0),
        ('4', 0),
        ('9', 0),
        ('3', 0),
        ('0', 0),
    ];
    let iw = usize::from(body.width).saturating_sub(4);
    let h = usize::from(body.height);
    let mut sizes: Vec<usize> = ORDER
        .iter()
        .map(|(k, _)| panel(cx.m, cx.view, *k, iw, 3).1.len() + 2)
        .collect();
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
    let mut used = 0;
    for ((k, _), size) in ORDER.iter().zip(sizes) {
        // a box is drawn whole or not at all
        if size >= 3 && used + size <= h {
            let r = Rect::new(body.x, body.y + used as u16, body.width, size as u16);
            PanelBox { key: *k, rows: 3 }.render(cx, r, buf);
            used += size;
        }
    }
}

/// How many columns a screen of `width` cells sets its panels in.
pub fn columns_for(width: u16) -> usize {
    if width >= 160 {
        3
    } else if width >= 100 {
        2
    } else {
        1
    }
}

/// A screen's panels in columns: dealt out in order of importance, each column's rows shared
/// as in [`vstack`]; a panel that does not fit its floor is left out.
fn columns(cx: &Cx<'_>, keys: &[char], body: Rect, buf: &mut Buffer) {
    let n = columns_for(body.width).min(keys.len()).max(1);
    let gap = 1u16;
    let cw = (body.width.saturating_sub(gap * (n as u16 - 1))) / n as u16;
    for c in 0..n {
        let mine: Vec<char> = keys.iter().copied().skip(c).step_by(n).collect();
        let floor: u16 = mine
            .iter()
            .filter_map(|k| spec::panel(*k))
            .map(|p| p.min)
            .sum();
        let fits: Vec<char> = if floor <= body.height {
            mine
        } else {
            mine.into_iter().take(1).collect()
        };
        let x = body.x + c as u16 * (cw + gap);
        let w = if c + 1 == n {
            body.x + body.width - x
        } else {
            cw
        };
        vstack(cx, &fits, Rect::new(x, body.y, w, body.height), buf);
    }
}

/// What a screen too small to draw on shows.
pub fn too_small(theme: &Theme, w: u16, h: u16) -> Buffer {
    let area = Rect::new(0, 0, w, h);
    let mut buf = Buffer::empty(area);
    let text = format!(
        "mesh top needs {}×{} cells, this terminal has {w}×{h}; q quits",
        MIN.0, MIN.1
    );
    Paragraph::new(Line::styled(text, theme.style(Role::Warn, true)))
        .wrap(ratatui::widgets::Wrap { trim: true })
        .render(area, &mut buf);
    buf
}

/// The buffer as plain lines, one per row, every line its width in cells.
pub fn plain(buf: &Buffer) -> Vec<String> {
    rows(buf, |_, _, _| {})
}

/// The buffer as lines with SGR colour runs, a reset at the end of every coloured run.
pub fn ansi(buf: &Buffer) -> Vec<String> {
    rows(buf, |cell, out, prev| {
        let mut style = Style::default().add_modifier(cell.modifier);
        if cell.fg != Color::Reset {
            style = style.fg(cell.fg);
        }
        if cell.bg != Color::Reset {
            style = style.bg(cell.bg);
        }
        if style != *prev {
            out.push_str("\x1b[0m");
            out.push_str(&sgr(&style));
            *prev = style;
        }
    })
}

/// The rows of a buffer, `before` called ahead of every cell's symbol with the style so far.
fn rows(
    buf: &Buffer,
    mut before: impl FnMut(&ratatui::buffer::Cell, &mut String, &mut Style),
) -> Vec<String> {
    let area = buf.area;
    let mut out = Vec::with_capacity(usize::from(area.height));
    for y in area.top()..area.bottom() {
        let mut line = String::new();
        let mut prev = Style::default();
        let mut next = area.left();
        for x in area.left()..area.right() {
            if x < next {
                // a cell a wide character before it covers
                continue;
            }
            let cell = &buf[(x, y)];
            let sym = cell.symbol();
            before(cell, &mut line, &mut prev);
            line.push_str(sym);
            next = x + (Span::raw(sym).width() as u16).max(1);
        }
        if prev != Style::default() {
            line.push_str("\x1b[0m");
        }
        out.push(line);
    }
    out
}

/// The SGR sequence of a style (an empty string for the default).
fn sgr(s: &Style) -> String {
    let mut codes: Vec<String> = Vec::new();
    let m = s.add_modifier;
    if m.contains(Modifier::BOLD) {
        codes.push("1".into());
    }
    if m.contains(Modifier::REVERSED) {
        codes.push("7".into());
    }
    if let Some(c) = s.fg.and_then(|c| colour_code(c, 38)) {
        codes.push(c);
    }
    if let Some(c) = s.bg.and_then(|c| colour_code(c, 48)) {
        codes.push(c);
    }
    if codes.is_empty() {
        String::new()
    } else {
        format!("\x1b[{}m", codes.join(";"))
    }
}

/// The SGR parameters of a colour as a foreground (`38`) or background (`48`).
fn colour_code(c: Color, ground: u8) -> Option<String> {
    let base = |n: u8| Some(format!("{}", if ground == 38 { 30 + n } else { 40 + n }));
    let bright = |n: u8| Some(format!("{}", if ground == 38 { 90 + n } else { 100 + n }));
    match c {
        Color::Reset => None,
        Color::Black => base(0),
        Color::Red => base(1),
        Color::Green => base(2),
        Color::Yellow => base(3),
        Color::Blue => base(4),
        Color::Magenta => base(5),
        Color::Cyan => base(6),
        Color::Gray => base(7),
        Color::DarkGray => bright(0),
        Color::LightRed => bright(1),
        Color::LightGreen => bright(2),
        Color::LightYellow => bright(3),
        Color::LightBlue => bright(4),
        Color::LightMagenta => bright(5),
        Color::LightCyan => bright(6),
        Color::White => bright(7),
        Color::Indexed(i) => Some(format!("{ground};5;{i}")),
        Color::Rgb(r, g, b) => Some(format!("{ground};2;{r};{g};{b}")),
    }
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
    use super::super::model::tests::overview;
    use super::super::theme::Depth;
    use super::*;

    fn text(m: &Overview, p: &Page, w: u16, h: u16) -> Vec<String> {
        plain(&page(m, p, &Theme::new(Depth::None), w, h))
    }

    #[test]
    fn every_size_is_exactly_its_cells_and_every_screen_draws() {
        let m = overview();
        for (w, h) in [
            (40, 10),
            (80, 24),
            (100, 30),
            (150, 40),
            (187, 53),
            (220, 60),
        ] {
            for screen in 0..SCREENS.len() {
                let p = Page {
                    screen,
                    tabs: true,
                    footer: true,
                    ..Page::default()
                };
                let lines = text(&m, &p, w, h);
                assert_eq!(lines.len(), usize::from(h));
                for l in &lines {
                    assert_eq!(cells(l), usize::from(w), "{w}x{h} screen {screen}: {l}");
                }
                assert!(lines[4].contains("F1 Overview"), "{}", lines[4]);
                assert!(lines[usize::from(h) - 1].starts_with("1-9/0"));
            }
        }
        // a tall overview has room for the automation panel; a short one leaves it to its key
        let overview_of = |w, h| text(&m, &Page::default(), w, h).join("\n");
        assert!(overview_of(220, 70).contains("[a] AUTOMATION"));
        assert!(!overview_of(187, 40).contains("[a] AUTOMATION"));
    }

    #[test]
    fn a_box_is_its_width_and_counts_what_does_not_fit() {
        let theme = Theme::new(Depth::None);
        let mut buf = Buffer::empty(Rect::new(0, 0, 12, 4));
        draw_box(
            "[1] T",
            &["a".into(), "日本語".into()],
            buf.area,
            &mut buf,
            &theme,
            0,
        );
        let b = plain(&buf);
        assert_eq!(b[0], "╭─ [1] T ──╮");
        assert_eq!(b[2], "│ 日本語   │");
        assert_eq!(b[3], "╰──────────╯");
        let lines: Vec<String> = (0..10).map(|i| i.to_string()).collect();
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 5));
        draw_box("[7] GITHUB", &lines, buf.area, &mut buf, &theme, 0);
        assert!(plain(&buf)[3].contains("… 8 more · key 7 shows all"));
        let mut buf = Buffer::empty(Rect::new(0, 0, 30, 4));
        draw_box("NO KEY", &lines, buf.area, &mut buf, &theme, 0);
        let p = plain(&buf);
        assert!(
            p[2].starts_with("│ … 9 more  ") && !p[2].contains("key"),
            "{p:?}"
        );
        // too small to be a box: nothing is drawn
        let mut buf = Buffer::empty(Rect::new(0, 0, 3, 1));
        draw_box("x", &lines, buf.area, &mut buf, &theme, 0);
        assert_eq!(plain(&buf), vec!["   "]);
    }

    #[test]
    fn zoom_help_and_the_small_screen() {
        let m = overview();
        for k in spec::PANELS.iter().map(|p| p.key) {
            let p = Page {
                zoom: Some(k),
                ..Page::default()
            };
            let lines = text(&m, &p, 120, 30);
            assert!(lines[4].starts_with(&format!("╭─ [{k}] ")), "{}", lines[4]);
        }
        let p = Page {
            help: true,
            footer: true,
            tags: vec!["PAUSED".into()],
            ..Page::default()
        };
        let lines = text(&m, &p, 160, 45);
        assert!(lines.iter().any(|l| l.contains("[?] HELP")));
        assert!(lines[1].contains("PAUSED"));
        let small = plain(&too_small(&Theme::new(Depth::None), 40, 10));
        assert!(small.join(" ").contains("needs 60×20"), "{small:?}");
        assert_eq!(columns_for(170), 3);
        assert_eq!(columns_for(120), 2);
        assert_eq!(columns_for(80), 1);
        // a screen of columns too short for its panels keeps the first of each column
        let p = Page {
            screen: 1,
            ..Page::default()
        };
        let lines = text(&m, &p, 80, 9);
        assert!(
            lines.iter().any(|l| l.contains("[1] MACHINES")),
            "{lines:?}"
        );
    }

    #[test]
    fn colour_is_in_the_cells_and_moves_nothing() {
        let m = overview();
        let p = Page::default();
        for depth in [Depth::True, Depth::Ansi256, Depth::Ansi16] {
            let buf = page(&m, &p, &Theme::new(depth), 187, 53);
            let coloured = ansi(&buf);
            assert!(coloured.iter().any(|l| l.contains("\x1b[")), "{depth:?}");
            let stripped: Vec<String> = coloured.iter().map(|l| strip(l)).collect();
            assert_eq!(stripped, plain(&buf), "{depth:?}");
        }
        let none = page(&m, &p, &Theme::new(Depth::None), 187, 53);
        assert!(
            ansi(&none).iter().all(|l| !l.contains("38;")),
            "no colour at all without colour"
        );
        assert_eq!(sgr(&Style::default()), "");
        assert_eq!(
            sgr(&Style::default().fg(Color::Red).bg(Color::LightBlue)),
            "\x1b[31;104m"
        );
        for c in [
            Color::Black,
            Color::Green,
            Color::Yellow,
            Color::Blue,
            Color::Magenta,
            Color::Cyan,
            Color::Gray,
            Color::DarkGray,
            Color::LightGreen,
            Color::LightYellow,
            Color::LightMagenta,
            Color::LightCyan,
            Color::White,
            Color::Indexed(3),
            Color::Rgb(1, 2, 3),
        ] {
            assert!(colour_code(c, 38).is_some());
            assert!(colour_code(c, 48).is_some());
        }
        assert!(colour_code(Color::Reset, 38).is_none());
    }

    #[test]
    fn a_screen_whose_worst_finding_is_a_warning_has_a_warning_badge() {
        use super::super::model::Alert;
        let m = Overview {
            alerts: vec![Alert {
                severity: Severity::Warning,
                text: "disk alpha 91% used".into(),
            }],
            ..Overview::default()
        };
        let theme = Theme::new(Depth::Ansi16);
        let p = Page {
            tabs: true,
            ..Page::default()
        };
        let buf = page(&m, &p, &theme, 120, 30);
        let warn = theme.style(Role::Warn, true).fg;
        assert!(warn.is_some());
        assert!(
            (0..120).any(|x| Some(buf[(x, 4)].fg) == warn),
            "{}",
            plain(&buf)[4]
        );
    }

    #[test]
    fn a_column_of_no_boxes_draws_nothing() {
        let (m, view, theme) = (overview(), View::default(), Theme::new(Depth::None));
        let cx = Cx {
            m: &m,
            view: &view,
            theme: &theme,
        };
        let mut buf = Buffer::empty(Rect::new(0, 0, 20, 5));
        vstack(&cx, &[], buf.area, &mut buf);
        assert!(plain(&buf).iter().all(|l| l.trim().is_empty()));
    }

    #[test]
    fn a_background_and_reverse_video_are_in_the_escapes() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 2, 1));
        buf[(0, 0)].set_style(
            Style::default()
                .bg(Color::Blue)
                .add_modifier(Modifier::REVERSED),
        );
        let line = &ansi(&buf)[0];
        assert!(line.contains("\x1b[7;44m"), "{line:?}");
        assert_eq!(strip(line), "  ");
    }

    #[test]
    fn a_grid_too_short_for_its_third_row_leaves_it_out() {
        let m = overview();
        let grid_of = |h| text(&m, &Page::default(), 187, h).join("\n");
        // a body of 28 rows is a grid; rows A and B leave fewer than three for row C
        let short = grid_of(32);
        assert!(short.contains("[7] ") && !short.contains("[8] "), "{short}");
        let tall = grid_of(34);
        assert!(tall.contains("[7] ") && tall.contains("[8] "), "{tall}");
    }

    #[test]
    fn a_click_finds_its_tab() {
        let m = overview();
        assert_eq!(tab_at(&m, 0), Some(0));
        assert_eq!(tab_at(&m, 400), None);
        let mut x = 0;
        while tab_at(&m, x) == Some(0) {
            x += 1;
        }
        assert_eq!(tab_at(&m, x + 1), Some(1));
    }

    #[test]
    fn only_a_one_box_line_is_marked_for_a_transcript() {
        assert_eq!(diff_mark("│ ■ CRIT  ci master failed │"), '-');
        assert_eq!(diff_mark("│ 12:00 - CI ci FAILED on x │"), '-');
        assert_eq!(diff_mark("│ ● all clear: nothing critical │"), '+');
        assert_eq!(diff_mark("│ 12:00 + master moved │"), '+');
        assert_eq!(diff_mark("│ 12:00 · PR #1 opened │"), ' ');
        assert_eq!(diff_mark("│ ■ CRIT │ │ alpha │"), ' ');
        assert_eq!(diff_mark("║ ■ CRITICAL ║"), ' ');
        assert_eq!(diff_mark("│ ab:cd + x │"), ' ');
    }

    /// A line with its SGR codes taken out.
    pub(crate) fn strip(line: &str) -> String {
        let mut out = String::new();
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
}
