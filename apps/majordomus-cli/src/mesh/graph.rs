//! The mesh, drawn (I4938).
//!
//! One renderer turns the peer tree (`mesh.peers`) and the fold's summary (`mesh.state`)
//! into text a person reads at a glance: the machines and the link from here to each, who
//! works where (machine → live runtime → active session, with the claims each holds), and
//! the whole fold as bars. Every surface that shows the mesh as a picture — `majordomus mesh
//! graph`, the MCP tool, the HTTP route, the box `env enter` prints on entry and the briefing
//! a provider's session starts with — shows this text, so the picture is drawn once.
//!
//! The renderer is pure: it reads the two answers and nothing else, so what a reader sees is
//! asserted here without a mesh, a terminal or a clock. It never emits a control character
//! (an intent or a branch is written by a peer, and a peer's text must not reach a terminal
//! as an escape sequence), it never writes past the width it is given, and its ASCII form
//! holds no character outside ASCII.

use std::collections::BTreeMap;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::capability::builtin::mesh::{MachineNode, PeerTree, RuntimeNode, SessionNode};
use crate::mesh::cooperation::{LinkState, PeerView};
use crate::mesh::journal::StreamLiveness;
use crate::mesh::page::Summary;

/// How much of the mesh a drawing carries.
///
/// ```
/// use majordomus_cli::mesh::graph::Form;
///
/// assert_eq!(Form::default(), Form::Full);
/// assert_eq!(serde_json::to_value(Form::Compact).unwrap(), "compact");
/// ```
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Form {
    /// Topology, who works where, and the fold: the whole picture.
    #[default]
    Full,
    /// One line per machine and one for the fold: what an entry banner or a briefing can
    /// afford on every start.
    Compact,
}

/// How a drawing is drawn: its form, its alphabet and its width.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Style {
    /// Full or compact.
    pub form: Form,
    /// Box-drawing and bullet characters when true; ASCII alone when false.
    pub unicode: bool,
    /// No line is wider than this many characters.
    pub width: usize,
}

impl Default for Style {
    fn default() -> Self {
        Self {
            form: Form::Full,
            unicode: true,
            width: DEFAULT_WIDTH,
        }
    }
}

/// The width a drawing is given when nobody says.
pub const DEFAULT_WIDTH: usize = 100;
/// The narrowest width a drawing accepts; a narrower request is drawn at this width.
pub const MIN_WIDTH: usize = 40;
/// The widest width a drawing accepts.
pub const MAX_WIDTH: usize = 400;

/// The characters a drawing is made of.
struct Glyphs {
    tee: &'static str,
    corner: &'static str,
    pipe: &'static str,
    blank: &'static str,
    rule: char,
    bar: char,
    gap: char,
    star: &'static str,
    live: &'static str,
    idle: &'static str,
    down: &'static str,
    degraded: &'static str,
    review: &'static str,
    dot: &'static str,
    ellipsis: &'static str,
    arrow: &'static str,
}

const UNICODE: Glyphs = Glyphs {
    tee: "├─ ",
    corner: "└─ ",
    pipe: "│  ",
    blank: "   ",
    rule: '═',
    bar: '█',
    gap: '░',
    star: "★",
    live: "●",
    idle: "○",
    down: "✗",
    degraded: "~",
    review: "◆",
    dot: "·",
    ellipsis: "…",
    arrow: "→",
};

const ASCII: Glyphs = Glyphs {
    tee: "+- ",
    corner: "`- ",
    pipe: "|  ",
    blank: "   ",
    rule: '=',
    bar: '#',
    gap: '.',
    star: "*",
    live: "o",
    idle: "-",
    down: "x",
    degraded: "~",
    review: "R",
    dot: "/",
    ellipsis: "...",
    arrow: "->",
};

/// Draw the mesh.
///
/// `summary` is the fold's summary when the caller has it; without it the drawing carries
/// the topology and who works where, and says nothing about the fold rather than inventing
/// counts.
pub(crate) fn draw(tree: &PeerTree, summary: Option<&Summary>, style: &Style) -> String {
    let width = style.width.clamp(MIN_WIDTH, MAX_WIDTH);
    let g = if style.unicode { &UNICODE } else { &ASCII };
    let mut lines: Vec<String> = Vec::new();
    if !tree.active {
        lines.push(format!(
            "mesh: not active{}",
            tree.reason
                .as_deref()
                .map(|r| format!(" {} {}", g.dot, r))
                .unwrap_or_default()
        ));
        return finish(lines, width, g);
    }
    match style.form {
        Form::Compact => compact(tree, summary, g, &mut lines),
        Form::Full => full(tree, summary, g, width, &mut lines),
    }
    finish(lines, width, g)
}

/// What one machine is, counted.
struct Tally {
    runtimes: usize,
    live: usize,
    sessions: usize,
    claims: usize,
}

fn tally(m: &MachineNode) -> Tally {
    let mut t = Tally {
        runtimes: m.runtimes.len(),
        live: 0,
        sessions: 0,
        claims: 0,
    };
    for r in &m.runtimes {
        if r.liveness.is_alive() {
            t.live += 1;
        }
        let active: Vec<&SessionNode> = r.sessions.iter().filter(|s| is_active(s)).collect();
        t.sessions += active.len();
        t.claims += active.iter().map(|s| s.claims_held).sum::<usize>();
    }
    t
}

fn is_active(s: &SessionNode) -> bool {
    matches!(s.state, crate::mesh::state::SessionState::Active)
}

/// The link from here that best describes a machine: the healthiest link to any of its
/// runtimes, so a machine one of whose hubs answers is not drawn as cut off.
fn machine_link(m: &MachineNode) -> Option<&PeerView> {
    m.runtimes
        .iter()
        .filter_map(|r| r.link.as_ref())
        .min_by_key(|l| link_rank(l.state))
}

fn link_rank(s: LinkState) -> u8 {
    match s {
        LinkState::Connected => 0,
        LinkState::Degraded => 1,
        LinkState::Connecting => 2,
        LinkState::Unreachable => 3,
        LinkState::Expired => 4,
    }
}

fn link_word(s: LinkState) -> &'static str {
    match s {
        LinkState::Connected => "connected",
        LinkState::Degraded => "degraded",
        LinkState::Connecting => "connecting",
        LinkState::Unreachable => "unreachable",
        LinkState::Expired => "expired",
    }
}

fn link_glyph(s: LinkState, g: &Glyphs) -> &'static str {
    match s {
        LinkState::Connected => g.live,
        LinkState::Degraded | LinkState::Connecting => g.degraded,
        LinkState::Unreachable | LinkState::Expired => g.down,
    }
}

fn link_text(l: &PeerView, g: &Glyphs) -> String {
    let mut text = format!("{} {}", link_glyph(l.state, g), link_word(l.state));
    if let Some(rtt) = l.rtt_ms {
        text.push_str(&format!(" {rtt} ms"));
    }
    text
}

fn short(id: &str) -> &str {
    // `<node>-<runtime>`: the runtime half, eight characters, is what tells two apart
    let tail = id.rsplit('-').next().unwrap_or(id);
    &tail[..tail.len().min(8)]
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

fn header(tree: &PeerTree, g: &Glyphs) -> String {
    let machines = tree.machines.len();
    let (mut runtimes, mut live, mut sessions) = (0, 0, 0);
    for m in &tree.machines {
        let t = tally(m);
        runtimes += t.runtimes;
        live += t.live;
        sessions += t.sessions;
    }
    let mut line = format!(
        "MESH  {} {d} {} ({live} live) {d} {}",
        plural(machines, "machine", "machines"),
        plural(runtimes, "runtime", "runtimes"),
        plural(sessions, "active session", "active sessions"),
        d = g.dot,
    );
    if let Some(digest) = &tree.digest {
        line.push_str(&format!(" {} digest {}", g.dot, &digest[..digest.len().min(8)]));
    }
    line
}

fn machine_line(m: &MachineNode, g: &Glyphs) -> String {
    let t = tally(m);
    let mark = if m.local { g.star } else if t.live > 0 { g.live } else { g.idle };
    let mut line = format!(
        "{mark} {:<10} {:>3}/{:<3} live {d} {} {d} {}",
        clean(&m.name),
        t.live,
        t.runtimes,
        plural(t.sessions, "session", "sessions"),
        plural(t.claims, "claim", "claims"),
        d = g.dot,
    );
    if m.local {
        line.push_str(&format!(" {d} this machine", d = g.dot));
    }
    if let Some(l) = machine_link(m) {
        line.push_str(&format!(" {d} link {}", link_text(l, g), d = g.dot));
    }
    line
}

fn compact(tree: &PeerTree, summary: Option<&Summary>, g: &Glyphs, lines: &mut Vec<String>) {
    lines.push(header(tree, g));
    for m in &tree.machines {
        lines.push(format!("  {}", machine_line(m, g)));
    }
    if let Some(s) = summary {
        lines.push(format!("  {}", fold_line(s, g)));
    }
}

fn fold_line(s: &Summary, g: &Glyphs) -> String {
    format!(
        "fold {d} claims {} held, {} conflicted {d} {} overlaps {d} {} open {d} {} untaken",
        s.claims.held,
        s.claims.conflicted,
        s.overlaps,
        plural(s.open_reviews.len() + s.open_reviews_not_listed, "review", "reviews"),
        plural(
            s.untaken_handovers.len() + s.untaken_handovers_not_listed,
            "handover",
            "handovers"
        ),
        d = g.dot,
    )
}

fn section(title: &str, width: usize, g: &Glyphs, lines: &mut Vec<String>) {
    let rule: String = std::iter::repeat(g.rule).take(width).collect();
    lines.push(String::new());
    lines.push(rule.clone());
    lines.push(format!(" {title}"));
    lines.push(rule);
}

fn full(
    tree: &PeerTree,
    summary: Option<&Summary>,
    g: &Glyphs,
    width: usize,
    lines: &mut Vec<String>,
) {
    lines.push(header(tree, g));

    section("TOPOLOGY  (the link from here to each machine)", width, g, lines);
    let count = tree.machines.len();
    for (i, m) in tree.machines.iter().enumerate() {
        let branch = if i + 1 == count { g.corner } else { g.tee };
        lines.push(format!("{branch}{}", machine_line(m, g)));
    }

    section("WHO WORKS WHERE  (machine → live runtime → active session  [claims held])", width, g, lines);
    for m in &tree.machines {
        who(m, g, lines);
    }

    if let Some(s) = summary {
        section("FOLD  (the whole journal)", width, g, lines);
        fold(s, g, lines);
        section("RUNTIMES PER MACHINE  (live / all)", width, g, lines);
        runtimes_bars(tree, g, lines);
    }
    if !tree.refused.is_empty() {
        lines.push(String::new());
        lines.push(format!(
            "refused candidates: {} (`majordomus mesh peers` names each)",
            tree.refused.len()
        ));
    }
}

fn who(m: &MachineNode, g: &Glyphs, lines: &mut Vec<String>) {
    let t = tally(m);
    let expired = t.runtimes - t.live;
    lines.push(format!(
        "{} {}{}",
        clean(&m.name),
        if m.local { format!("({}) ", "this machine") } else { String::new() },
        if expired > 0 {
            format!("{} {} expired runtime(s) not drawn", g.dot, expired)
        } else {
            String::new()
        }
    ));
    let alive: Vec<&RuntimeNode> = m.runtimes.iter().filter(|r| r.liveness.is_alive()).collect();
    if alive.is_empty() {
        lines.push(format!("{}(no live runtime)", g.corner));
    }
    for (i, r) in alive.iter().enumerate() {
        let last = i + 1 == alive.len();
        let (branch, indent) = if last { (g.corner, g.blank) } else { (g.tee, g.pipe) };
        let sessions: Vec<&SessionNode> = r.sessions.iter().filter(|s| is_active(s)).collect();
        let held: usize = sessions.iter().map(|s| s.claims_held).sum();
        let mut line = format!("{branch}{}", short(&r.runtime));
        if r.liveness == StreamLiveness::Own {
            line.push_str(" (this runtime)");
        }
        if let Some(l) = &r.link {
            line.push_str(&format!(" {d} hub {} {}", clean(&l.version), link_text(l, g), d = g.dot));
        }
        if sessions.is_empty() {
            line.push_str(&format!(" {d} idle", d = g.dot));
        } else {
            line.push_str(&format!(
                " {d} {} {d} {}",
                plural(sessions.len(), "session", "sessions"),
                plural(held, "claim", "claims"),
                d = g.dot
            ));
        }
        lines.push(line);
        for (j, s) in sessions.iter().enumerate() {
            let branch = if j + 1 == sessions.len() { g.corner } else { g.tee };
            lines.push(format!("{indent}{branch}{}", session_line(s, g)));
        }
    }
}

fn session_line(s: &SessionNode, g: &Glyphs) -> String {
    let info = &s.info;
    let who = info
        .worker
        .as_deref()
        .filter(|w| !w.is_empty())
        .unwrap_or(info.client.as_str());
    let mut line = format!("{} [{}] {}", clean(&info.session), s.claims_held, clean(who));
    if let Some(issue) = &info.issue {
        line.push_str(&format!(" {}", clean(issue)));
    }
    if !s.reviews.is_empty() {
        line.push_str(&format!(" {}review", g.review));
    }
    if let Some(blocked) = &s.blocked {
        line.push_str(&format!(" {} blocked: {}", g.down, clean(blocked)));
    }
    if let Some(intent) = info.intent.as_deref().filter(|i| !i.is_empty()) {
        line.push_str(&format!(" {} {}", g.arrow, clean(intent)));
    } else if let Some(branch) = &info.branch {
        line.push_str(&format!(" {} {}", g.arrow, clean(branch)));
    }
    line
}

const BAR: usize = 30;

fn bar(part: usize, whole: usize, g: &Glyphs) -> String {
    let filled = if whole == 0 {
        0
    } else {
        // round up, so that one of many is still seen
        (part * BAR).div_ceil(whole).min(BAR)
    };
    let mut s: String = std::iter::repeat(g.bar).take(filled).collect();
    s.extend(std::iter::repeat(g.gap).take(BAR - filled));
    s
}

fn percent(part: usize, whole: usize) -> usize {
    if whole == 0 {
        0
    } else {
        (part * 100 + whole / 2) / whole
    }
}

fn fold(s: &Summary, g: &Glyphs, lines: &mut Vec<String>) {
    let sessions = s.sessions.active + s.sessions.closed + s.sessions.expired;
    let rows = [
        ("sessions", "active", s.sessions.active, sessions),
        ("", "closed", s.sessions.closed, sessions),
        ("", "expired", s.sessions.expired, sessions),
    ];
    for (group, label, n, whole) in rows {
        lines.push(format!(
            "{group:<9} {label:<10} {n:>6}  {} {:>3} %",
            bar(n, whole, g),
            percent(n, whole)
        ));
    }
    let claims = s.claims.held
        + s.claims.conflicted
        + s.claims.released
        + s.claims.expired
        + s.claims.suspended;
    let rows = [
        ("claims", "held", s.claims.held),
        ("", "conflicted", s.claims.conflicted),
        ("", "released", s.claims.released),
        ("", "expired", s.claims.expired),
        ("", "suspended", s.claims.suspended),
    ];
    for (group, label, n) in rows {
        if group.is_empty() && n == 0 && label != "conflicted" {
            continue;
        }
        lines.push(format!(
            "{group:<9} {label:<10} {n:>6}  {} {:>3} %",
            bar(n, claims, g),
            percent(n, claims)
        ));
    }
    lines.push(format!("{:<9} {:<10} {:>6}", "overlaps", "advisory", s.overlaps));
    let reviews = s.open_reviews.len() + s.open_reviews_not_listed;
    lines.push(format!("{:<9} {:<10} {:>6}", "reviews", "open", reviews));
    for r in &s.open_reviews {
        lines.push(format!("{}{}{}", g.blank, g.tee, clean(&r.subject)));
    }
    let handovers = s.untaken_handovers.len() + s.untaken_handovers_not_listed;
    lines.push(format!("{:<9} {:<10} {:>6}", "handovers", "untaken", handovers));
    let count = s.untaken_handovers.len();
    for (i, h) in s.untaken_handovers.iter().enumerate() {
        let branch = if i + 1 == count { g.corner } else { g.tee };
        lines.push(format!(
            "{}{branch}{} {} (from {})",
            g.blank,
            h.issue.as_deref().map(clean).unwrap_or_else(|| "-".into()),
            h.branch.as_deref().map(clean).unwrap_or_default(),
            short(&h.runtime)
        ));
    }
    if s.records > 0 || s.record_conflicts > 0 {
        lines.push(format!(
            "{:<9} {:<10} {:>6}  ({} live, {} conflicted)",
            "records", "typed", s.records, s.live_records, s.record_conflicts
        ));
    }
}

fn runtimes_bars(tree: &PeerTree, g: &Glyphs, lines: &mut Vec<String>) {
    // widest first, so the eye finds where the mesh's weight is
    let mut rows: BTreeMap<(usize, String), (usize, usize)> = BTreeMap::new();
    for m in &tree.machines {
        let t = tally(m);
        rows.insert((usize::MAX - t.runtimes, clean(&m.name)), (t.live, t.runtimes));
    }
    for ((_, name), (live, all)) in rows {
        lines.push(format!("{name:<10} {} {live:>3}/{all}", bar(live, all, g)));
    }
}

/// A peer's text, made safe for a terminal: every control character becomes a space, runs
/// of white space become one.
fn clean(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for c in text.chars() {
        let c = if c.is_control() { ' ' } else { c };
        if c.is_whitespace() {
            if !space && !out.is_empty() {
                out.push(' ');
            }
            space = true;
        } else {
            out.push(c);
            space = false;
        }
    }
    out.trim_end().to_string()
}

/// Every line cut to the width, and in the ASCII alphabet every character outside ASCII
/// replaced, so that a peer's non-ASCII text cannot break an ASCII terminal.
fn finish(lines: Vec<String>, width: usize, g: &Glyphs) -> String {
    let ascii = g.rule == '=';
    let mut out = String::new();
    for line in lines {
        let line = if ascii {
            line.chars().map(|c| if c.is_ascii() { c } else { '?' }).collect()
        } else {
            line
        };
        out.push_str(&cut(&line, width, g.ellipsis));
        out.push('\n');
    }
    out
}

fn cut(line: &str, width: usize, ellipsis: &str) -> String {
    let count = line.chars().count();
    if count <= width {
        return line.trim_end().to_string();
    }
    let keep = width.saturating_sub(ellipsis.chars().count());
    let mut s: String = line.chars().take(keep).collect();
    s.push_str(ellipsis);
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mesh of three machines as `mesh.peers` answers it: this machine with its own
    /// runtime and a session, a remote machine whose hub is connected and holds two
    /// sessions, one with a review, and a remote machine whose only link is unreachable and
    /// whose other runtime expired.
    fn tree() -> PeerTree {
        serde_json::from_value(serde_json::json!({
            "active": true,
            "view": "summary",
            "runtime": "aaaa-1111111111111111",
            "repository": "r",
            "digest": "2128cd1ac4dae9114715667a672fc807",
            "refused": [],
            "machines": [
                {"node": "aaaa", "name": "aaaa", "local": true, "runtimes": [
                    {"runtime": "aaaa-1111111111111111", "this_runtime": true, "liveness": "own",
                     "last_beat_ms": 1000, "sessions": [
                        {"key": "s/board-p1", "info": {"session": "board-p1",
                         "client": "claude-code", "worker": "Claude Code",
                         "intent": "draw the mesh"},
                         "state": "active", "claims": [], "claims_held": 0, "reviews": []}]},
                    {"runtime": "aaaa-2222222222222222", "this_runtime": false,
                     "liveness": "expired", "sessions": []}]},
                {"node": "bbbb", "name": "bbbb", "local": false, "runtimes": [
                    {"runtime": "bbbb-3333333333333333", "this_runtime": false, "liveness": "live",
                     "last_beat_ms": 2000, "link": link("bbbb", "connected", 34),
                     "sessions": [
                        {"key": "s/w1", "info": {"session": "w1", "client": "codex",
                         "issue": "I4000", "intent": "first\u{1b}[31m red"},
                         "state": "active", "claims": [], "claims_held": 13, "reviews": ["r1"]},
                        {"key": "s/w2", "info": {"session": "w2", "client": "cli",
                         "intent": "second"},
                         "state": "active", "claims": [], "claims_held": 2, "reviews": []}]}]},
                {"node": "cccc", "name": "cccc", "local": false, "runtimes": [
                    {"runtime": "cccc-4444444444444444", "this_runtime": false, "liveness": "live",
                     "last_beat_ms": 3000, "link": link("cccc", "unreachable", 863),
                     "sessions": []},
                    {"runtime": "cccc-5555555555555555", "this_runtime": false,
                     "liveness": "expired", "sessions": []}]}
            ]
        }))
        .expect("a peer tree")
    }

    fn link(node: &str, state: &str, rtt: u64) -> serde_json::Value {
        serde_json::json!({
            "runtime": format!("{node}-x"), "node": node, "instance": "i", "name": node,
            "version": "1.4.0", "local": false,
            "trust": {"state": "trusted", "detail": "allowlist"},
            "protocol": 1, "features": [], "endpoints": [], "state": state,
            "outbound": true, "inbound": false, "rtt_ms": rtt, "failures": 0,
            "handshakes": 1, "reconnects": 0, "restarts": 0, "linked_at": "t"
        })
    }

    fn summary() -> Summary {
        serde_json::from_value(serde_json::json!({
            "digest": "2128cd1ac4dae9114715667a672fc807",
            "sessions": {"active": 3, "closed": 10, "expired": 87},
            "claims": {"held": 15, "conflicted": 0, "released": 50, "expired": 35, "suspended": 0},
            "overlaps": 4,
            "runtimes": [],
            "runtimes_not_listed": 0,
            "open_reviews": [],
            "open_reviews_not_listed": 0,
            "untaken_handovers": [{"id": "h", "runtime": "bbbb-9999999999999999",
                "branch": "evolve/x", "issue": "I4653", "published_lamport": 1}],
            "untaken_handovers_not_listed": 0
        }))
        .expect("a summary")
    }

    fn drawn(form: Form, unicode: bool, width: usize) -> String {
        draw(&tree(), Some(&summary()), &Style { form, unicode, width })
    }

    #[test]
    fn the_full_drawing_names_every_machine_link_and_active_session() {
        let text = drawn(Form::Full, true, 120);
        assert!(text.starts_with("MESH  3 machines · 5 runtimes (3 live) · 3 active sessions"));
        assert!(text.contains("digest 2128cd1a"));
        assert!(text.contains("★ aaaa"), "{text}");
        assert!(text.contains("this machine"));
        assert!(text.contains("link ● connected 34 ms"), "{text}");
        assert!(text.contains("link ✗ unreachable 863 ms"), "{text}");
        assert!(text.contains("board-p1 [0] Claude Code → draw the mesh"), "{text}");
        assert!(text.contains("w1 [13] codex I4000 ◆review"), "{text}");
        assert!(text.contains("(this runtime)"));
        assert!(text.contains("I4653 evolve/x"), "{text}");
    }

    #[test]
    fn expired_runtimes_are_counted_and_not_drawn() {
        let text = drawn(Form::Full, true, 120);
        assert!(!text.contains("22222222"), "{text}");
        assert!(text.contains("1 expired runtime(s) not drawn"));
    }

    #[test]
    fn the_compact_drawing_is_one_line_per_machine_and_one_for_the_fold() {
        let text = drawn(Form::Compact, true, 120);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 1 + 3 + 1, "{text}");
        assert!(lines[4].contains("claims 15 held"), "{text}");
    }

    #[test]
    fn no_line_is_wider_than_the_width_given() {
        for form in [Form::Full, Form::Compact] {
            for unicode in [true, false] {
                for width in [MIN_WIDTH, 60, 100] {
                    let text = drawn(form, unicode, width);
                    for line in text.lines() {
                        assert!(line.chars().count() <= width, "{width}: {line:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_ascii_drawing_holds_no_character_outside_ascii() {
        for form in [Form::Full, Form::Compact] {
            assert!(drawn(form, false, 120).is_ascii());
        }
    }

    #[test]
    fn a_peers_escape_sequence_never_reaches_the_terminal() {
        for form in [Form::Full, Form::Compact] {
            for unicode in [true, false] {
                let text = drawn(form, unicode, 200);
                assert!(!text.chars().any(|c| c.is_control() && c != '\n'), "{text:?}");
            }
        }
    }

    #[test]
    fn without_a_summary_nothing_about_the_fold_is_invented() {
        let text = draw(&tree(), None, &Style::default());
        assert!(!text.contains("FOLD"));
        assert!(text.contains("WHO WORKS WHERE"));
    }

    #[test]
    fn an_inactive_mesh_says_so_and_why() {
        let mut t = tree();
        t.active = false;
        t.reason = Some("no declaration".into());
        let text = draw(&t, None, &Style::default());
        assert_eq!(text, "mesh: not active · no declaration\n");
    }
}
