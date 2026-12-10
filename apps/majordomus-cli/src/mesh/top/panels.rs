//! The panels of `mesh top`: each a title and lines of plain text drawn from the
//! [`Overview`], cut to the inner width it is given. A panel's key (`1`–`9`, `0`, `k`, `n`,
//! `h`, `b`, `a`) is in its title and zooms it to the whole page; the registry of panels is
//! [`super::spec`].

use std::collections::BTreeMap;

use serde_json::Value;

use super::draw::{ago, bar, cells, clip, columns, gauge, ljust, rjust, short, spark};
use super::model::DISK_FLOOR_G;
use super::model::{count, items, list, minute, most_common, obj, text, Overview, Severity};

/// How WORK IN FLIGHT is ordered.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Sort {
    /// Who waits on a person, then who sits on claims, then the freshest.
    #[default]
    Attention,
    /// The freshest first.
    Fresh,
    /// By machine.
    Host,
    /// By client.
    Client,
}

impl Sort {
    /// Its name on the page.
    pub fn name(self) -> &'static str {
        match self {
            Sort::Attention => "attention",
            Sort::Fresh => "fresh",
            Sort::Host => "host",
            Sort::Client => "client",
        }
    }

    /// The next order `s` cycles to.
    pub fn next(self) -> Sort {
        match self {
            Sort::Attention => Sort::Fresh,
            Sort::Fresh => Sort::Host,
            Sort::Host => Sort::Client,
            Sort::Client => Sort::Attention,
        }
    }
}

/// What the reader chose to see: WORK filtered by a machine and ordered.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct View {
    /// Only this machine's work.
    pub host: Option<String>,
    /// The order of WORK.
    pub sort: Sort,
}

/// Panel `key` at inner width `iw`, its title carrying its key; `rows` is the height a chart
/// or a strip may take.
pub fn panel(
    m: &Overview,
    view: &View,
    key: char,
    iw: usize,
    rows: usize,
) -> (String, Vec<String>) {
    let (title, lines) = match key {
        '1' => machines(m, iw),
        '2' => health(m, iw),
        '3' => network(m, iw),
        '4' => trends(m, iw, rows),
        '5' => sessions(m, iw),
        '6' => cooperation(m, iw),
        '7' => github(m, iw),
        '8' => work(m, view, iw),
        '9' => signals(m, iw),
        '0' => sparklines(m, iw),
        'k' => coordination(m, iw),
        'n' => now(m, iw, rows),
        'h' => changes(m, iw),
        'a' => automation(m, iw),
        _ => blackboard(m, iw),
    };
    (format!("[{key}] {title}"), lines)
}

/// `1,234,567`.
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn machines(m: &Overview, iw: usize) -> (String, Vec<String>) {
    let head = format!(
        "{:<17}{:>6} {:<14}{:>6} {:>4} {:>4}  {:<18}{:<15}{:>7}  {:>4}",
        "HOST", "RT", "VERSION", "RTT", "SES", "CLM", "LOAD / CORES", "MEMORY", "DISK", "UP"
    );
    let mut lines = vec![head.clone(), "─".repeat(cells(&head))];
    for mc in &m.machines {
        let st = m.host_stats.get(&mc.node).cloned().unwrap_or_default();
        let vers = if mc.versions.is_empty() {
            m.node_versions.get(&mc.node).cloned().unwrap_or_default()
        } else {
            mc.versions.clone()
        };
        let vs = vers
            .iter()
            .take(2)
            .map(|(v, c)| {
                if *c > 1 {
                    format!("{v}×{c}")
                } else {
                    v.clone()
                }
            })
            .collect::<Vec<_>>()
            .join(",");
        let vs = if vs.is_empty() { "—".to_string() } else { vs };
        let rtt = mc
            .rtt
            .iter()
            .copied()
            .reduce(f64::max)
            .map_or_else(|| "—".to_string(), |r| format!("{r:.0}ms"));
        let ld = match (st.load, st.ncpu) {
            (Some(l), Some(n)) if n > 0 => {
                format!("{} {l:5.1}/{n:<3}", bar(l / n as f64 * 100.0, 100.0, 8))
            }
            (Some(l), _) => format!("{} {l:5.1}/?  ", "·".repeat(8)),
            _ => {
                let name = m.names.get(&mc.node);
                let off = m
                    .sources
                    .tailnet
                    .values()
                    .any(|t| Some(&t.name) == name && !t.online);
                let why = m.probe_errors.get(&mc.node).map_or(
                    if off { "tailnet offline" } else { "no probe" },
                    String::as_str,
                );
                format!("⚠ {why}")
            }
        };
        let mut dk = st
            .disk_free_g
            .map_or_else(|| "—".to_string(), |d| format!("{d:.0}G"));
        if st.disk_free_g.is_some_and(|d| d < DISK_FLOOR_G) {
            dk = format!("!{dk}");
        }
        let up = st
            .up_s
            .filter(|u| *u > 0.0)
            .map_or_else(|| "—".to_string(), |u| ago(u * 1000.0));
        let host = format!("{}{}", if mc.local { "★ " } else { "  " }, mc.host);
        let rest = if ld.starts_with('⚠') {
            ljust(&clip(&ld, 39), 40)
        } else {
            format!(
                "{}{}{}",
                ljust(&ld, 18),
                ljust(&gauge(st.mem_used_pct, 8), 15),
                rjust(&dk, 7)
            )
        };
        lines.push(format!(
            "{}{:>2}/{:<3} {}{} {:>4} {:>4}  {rest}  {}",
            ljust(&clip(&host, 16), 17),
            mc.rt_live,
            mc.rt_total,
            ljust(&clip(&vs, 13), 14),
            rjust(&rtt, 6),
            mc.sessions,
            mc.claims,
            rjust(&up, 4)
        ));
    }
    let off: std::collections::BTreeSet<&str> = m
        .sources
        .tailnet
        .values()
        .filter(|t| !t.online)
        .map(|t| t.name.as_str())
        .collect();
    let named: Vec<&str> = off.iter().copied().collect();
    lines.push(clip(
        &format!("tailnet offline {}: {}", off.len(), named.join(", ")),
        iw.max(cells(&head)),
    ));
    (
        "MACHINES  ★ this one · RT live/total · CLM claims held".into(),
        lines,
    )
}

fn health(m: &Overview, iw: usize) -> (String, Vec<String>) {
    let mut lines: Vec<String> = m
        .alerts
        .iter()
        .map(|a| clip(&format!("{}  {}", a.severity.mark(), a.text), iw))
        .collect();
    if lines.is_empty() {
        lines.push("● all clear".into());
    }
    (
        format!(
            "HEALTH  {}  {} findings",
            m.health.verdict(),
            m.alerts.len()
        ),
        lines,
    )
}

fn network(m: &Overview, iw: usize) -> (String, Vec<String>) {
    let status = obj(&m.sources.status);
    let mut lines = Vec::new();
    for p in status
        .get("providers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let id = p.get("id").and_then(Value::as_str).unwrap_or("?");
        lines.push(clip(
            &format!(
                "{} {id:<14} tx {:>7}  rx {:>8}  {}",
                if text(p, "state") == "running" {
                    "●"
                } else {
                    "○"
                },
                thousands(count(p, "sent").unwrap_or(0)),
                thousands(count(p, "received").unwrap_or(0)),
                text(p, "detail")
            ),
            iw,
        ));
    }
    let t = status.get("tallies").cloned().unwrap_or(Value::Null);
    let q = |k: &str| count(&t, k).map_or_else(|| "?".to_string(), |n| n.to_string());
    lines.push(clip(
        &format!(
            "nodes {} · trusted {} · present {} · accepted {} · replayed {}",
            q("nodes"),
            q("trusted"),
            q("present"),
            thousands(count(&t, "accepted").unwrap_or(0)),
            thousands(count(&t, "replayed").unwrap_or(0))
        ),
        iw,
    ));
    let refused: Vec<String> = status
        .get("refusals")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter_map(|(k, v)| Some((k, v.as_u64().filter(|n| *n > 0)?)))
        .map(|(k, n)| format!("{k} {}", thousands(n)))
        .collect();
    if !refused.is_empty() {
        lines.push(clip(&format!("refused {}", refused.join(" · ")), iw));
    }
    ("NETWORK  discovery providers".into(), lines)
}

fn trends(m: &Overview, iw: usize, rows: usize) -> (String, Vec<String>) {
    let cw = iw.saturating_sub(7).max(10);
    let mut lines = vec![format!(
        "mesh events / min · now {}",
        m.rate().map_or_else(|| "—".to_string(), short)
    )];
    lines.extend(columns(&m.rates, rows, cw, true));
    lines.push(format!(
        "changes / min · {} in the last 10 min",
        m.changes_10m
    ));
    let changes: Vec<Option<f64>> = m.change_rate.iter().map(|n| Some(*n as f64)).collect();
    lines.extend(columns(&changes, rows, cw, false));
    ("TRENDS  1 column = 1 minute".into(), lines)
}

/// Rows of `label bar count`, one per entry.
fn bars(entries: &[(String, u64)], mx: u64, iw: usize, label: usize) -> Vec<String> {
    let bw = iw.saturating_sub(label + 6).max(4);
    entries
        .iter()
        .map(|(k, n)| {
            format!(
                "{} {} {n:>3}",
                ljust(&clip(k, label), label),
                bar(*n as f64, mx as f64, bw)
            )
        })
        .collect()
}

fn sessions(m: &Overview, iw: usize) -> (String, Vec<String>) {
    let by_host = most_common(m.sessions.iter().map(|s| s.host.clone()));
    let by_client = most_common(m.sessions.iter().map(|s| s.client.clone()));
    let mx = by_host
        .iter()
        .chain(&by_client)
        .map(|(_, n)| *n)
        .max()
        .unwrap_or(1);
    let mut lines = vec!["by machine".to_string()];
    lines.extend(bars(&by_host[..by_host.len().min(6)], mx, iw, 15));
    lines.push("by client".into());
    lines.extend(bars(&by_client[..by_client.len().min(6)], mx, iw, 15));
    (format!("SESSIONS  {} active", m.sessions.len()), lines)
}

fn cooperation(m: &Overview, iw: usize) -> (String, Vec<String>) {
    let st = m.state();
    let ss = st.get("sessions").cloned().unwrap_or(Value::Null);
    let cl = st.get("claims").cloned().unwrap_or(Value::Null);
    let n = |v: &Value, k: &str| count(v, k).unwrap_or(0);
    let rows = [
        ("sessions active", n(&ss, "active")),
        ("sessions closed", n(&ss, "closed")),
        ("claims held", n(&cl, "held")),
        ("claims suspended", n(&cl, "suspended")),
        ("claims conflicted", n(&cl, "conflicted")),
        ("overlaps", n(st, "overlaps")),
    ];
    let mx = rows.iter().map(|(_, v)| *v).max().unwrap_or(0).max(1);
    let bw = iw.saturating_sub(23).max(4);
    let mut lines: Vec<String> = rows
        .iter()
        .map(|(k, v)| format!("{k:<17} {} {v:>4}", bar(*v as f64, mx as f64, bw)))
        .collect();
    let node = |runtime: &str| m.hn(runtime.split('-').next().unwrap_or(""));
    for r in items(st, "open_reviews") {
        lines.push(clip(
            &format!(
                "review   {} → {}",
                r.get("subject").and_then(Value::as_str).unwrap_or("?"),
                node(r.get("reviewer").and_then(Value::as_str).unwrap_or("?"))
            ),
            iw,
        ));
    }
    for h in items(st, "untaken_handovers") {
        lines.push(clip(
            &format!(
                "handover {} {} from {}",
                h.get("branch").and_then(Value::as_str).unwrap_or("?"),
                text(h, "issue"),
                node(h.get("runtime").and_then(Value::as_str).unwrap_or("?"))
            ),
            iw,
        ));
    }
    ("COOPERATION  journal state".into(), lines)
}

/// A pull request's merge state, `UNKNOWN` when it has none.
fn merge_state(p: &Value) -> String {
    let s = text(p, "mergeStateStatus");
    if s.is_empty() { "UNKNOWN" } else { s }.to_string()
}

fn github(m: &Overview, iw: usize) -> (String, Vec<String>) {
    const ORDER: [&str; 6] = ["CLEAN", "UNSTABLE", "BLOCKED", "BEHIND", "DIRTY", "UNKNOWN"];
    let prs = list(&m.sources.prs);
    let runs = list(&m.sources.runs);
    let counted = most_common(prs.iter().map(merge_state));
    // the merge states in the order a pull request moves through them, any other after
    let ms: Vec<(String, u64)> = ORDER
        .iter()
        .filter_map(|o| counted.iter().find(|(k, _)| k == o).cloned())
        .chain(
            counted
                .iter()
                .filter(|(k, _)| !ORDER.contains(&k.as_str()))
                .cloned(),
        )
        .collect();
    let rs = most_common(runs.iter().map(|r| {
        if text(r, "status") == "completed" {
            let c = text(r, "conclusion");
            if c.is_empty() { "?" } else { c }.to_string()
        } else {
            text(r, "status").to_string()
        }
    }));
    let mx = ms.iter().chain(&rs).map(|(_, n)| *n).max().unwrap_or(1);
    let drafts = prs
        .iter()
        .filter(|p| p.get("isDraft") == Some(&Value::Bool(true)))
        .count();
    let mut lines = vec![format!("open PRs {} · drafts {drafts}", prs.len())];
    let lower: Vec<(String, u64)> = ms.iter().map(|(k, n)| (k.to_lowercase(), *n)).collect();
    lines.extend(bars(&lower, mx, iw, 11));
    let master: Vec<String> = m
        .trunk_runs
        .iter()
        .filter(|r| r.name != "telemetry")
        .take(6)
        .map(|r| {
            let mark = match r.conclusion.as_str() {
                "success" => "✓",
                "failure" => "✗",
                _ => "·",
            };
            format!("{mark}{}", r.name)
        })
        .collect();
    lines.push(clip(
        &format!("{} {}", m.sources.trunk(), master.join(" ")),
        iw,
    ));
    // a failed run on the trunk says how old it is and which run to open
    for r in m.trunk_runs.iter().filter(|r| r.conclusion == "failure") {
        let age = r.at.map_or_else(
            || "?".to_string(),
            |t| ago(m.at.saturating_sub(t) as f64 * 1000.0),
        );
        lines.push(clip(&format!("✗{} run {} {age} ago", r.name, r.id), iw));
    }
    lines.extend(bars(&rs[..rs.len().min(6)], mx, iw, 11));
    (format!("GITHUB  last {} runs", runs.len()), lines)
}

/// The labels GitHub gives every self-hosted runner, which say nothing of one in particular.
const GENERIC_LABELS: [&str; 7] = [
    "self-hosted",
    "Linux",
    "macOS",
    "Windows",
    "X64",
    "ARM64",
    "ARM",
];

/// What runs CI and what acts without a person: the self-hosted runners against the queue,
/// the MCP servers running on this machine and the recorded decisions.
fn automation(m: &Overview, iw: usize) -> (String, Vec<String>) {
    let src = &m.sources;
    let queued = list(&src.queued).len();
    let busy = |r: &Value| r.get("busy") == Some(&Value::Bool(true));
    let mut lines = Vec::new();
    if src.runners.is_none() {
        lines.push(format!("runners  did not answer · {queued} runs queued"));
    }
    let rs = list(&src.runners);
    if src.runners.is_some() && rs.is_empty() {
        lines.push(format!("runners  none self-hosted · {queued} runs queued"));
    }
    if !rs.is_empty() {
        let on = rs.iter().filter(|r| text(r, "status") == "online").count();
        let working = rs.iter().filter(|r| busy(r)).count();
        lines.push(format!(
            "runners  {on}/{} online · {working} busy · {queued} runs queued",
            rs.len()
        ));
    }
    for r in rs {
        let online = text(r, "status") == "online";
        let (dot, state) = match (online, busy(r)) {
            (_, true) => ("●", "busy"),
            (true, false) => ("●", "idle"),
            (false, false) => ("○", "offline"),
        };
        let labels: Vec<&str> = r
            .get("labels")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|l| !GENERIC_LABELS.contains(l))
            .collect();
        lines.push(format!(
            "  {dot} {} {state:<8} {}",
            ljust(text(r, "name"), 12),
            labels.join(",")
        ));
    }
    match &src.mcp {
        None => lines.push("MCP      not read on this machine".into()),
        Some(servers) => lines.push(format!(
            "MCP      {} servers on this machine{}",
            servers.len(),
            if servers.is_empty() {
                String::new()
            } else {
                format!(": {}", servers.join(", "))
            }
        )),
    }
    match &src.decisions {
        None => lines.push("decisions did not answer".into()),
        Some(d) if d.is_empty() => lines.push("decisions none recorded".into()),
        Some(d) => {
            lines.push(format!("decisions {} recorded, newest first", d.len()));
            lines.extend(d.iter().take(3).map(|x| format!("  · {x}")));
        }
    }
    (
        "AUTOMATION  runners · queue · MCP · decisions".into(),
        lines.iter().map(|x| clip(x, iw)).collect(),
    )
}

fn work(m: &Overview, view: &View, iw: usize) -> (String, Vec<String>) {
    let idle = most_common(m.sessions.iter().filter(|s| s.idle).map(|s| s.host.clone()));
    let rows: Vec<_> = m
        .sessions
        .iter()
        .filter(|s| (!s.intent.is_empty() || !s.phase.is_empty()) && !s.idle)
        .filter(|s| view.host.as_ref().is_none_or(|h| *h == s.host))
        .collect();
    let mut rows: Vec<Row<'_>> = rows.into_iter().map(|s| Row::new(s, view.sort)).collect();
    crate::order::canonical(&mut rows);
    let rows: Vec<&super::model::Session> = rows.into_iter().map(|r| r.session).collect();
    let mut lines = vec![format!(
        "  {:<11} {:<11} {:<15} {:>4} {:>3}  DOING",
        "HOST", "CLIENT", "SESSION", "AGE", "CLM"
    )];
    for (h, n) in &idle {
        let first = m
            .sessions
            .iter()
            .filter(|s| s.idle && s.host == *h)
            .filter_map(|s| s.started)
            .min()
            .unwrap_or(0);
        lines.push(clip(
            &format!(
                "z {} {n} task sessions idle, opened since {}, no progress reported",
                ljust(&clip(h, 11), 11),
                &minute(first)[5..10]
            ),
            iw,
        ));
    }
    for s in &rows {
        let age = s.age_ms.map_or_else(|| "—".to_string(), ago);
        let mut doing = String::new();
        if !s.phase.is_empty() {
            doing = format!("[{}] ", s.phase);
        }
        doing.push_str(&s.intent);
        let mark = if s.blocked.is_some() {
            "!"
        } else if s.stalled {
            "~"
        } else {
            " "
        };
        lines.push(format!(
            "{mark} {} {} {} {:>4} {:>3}  {}",
            ljust(&clip(&s.host, 11), 11),
            ljust(&clip(&s.client, 11), 11),
            ljust(&clip(&s.id, 15), 15),
            age,
            s.claims,
            clip(&doing, iw.saturating_sub(52))
        ));
    }
    let idle_n: u64 = idle.iter().map(|(_, n)| n).sum();
    let mut title = format!(
        "WORK IN FLIGHT  {} working · {idle_n} idle (z) · ! blocked ~ stalled · sort {}",
        rows.len(),
        view.sort.name()
    );
    if let Some(h) = &view.host {
        title.push_str(&format!(" · host {h}"));
    }
    (title, lines)
}

/// A row of WORK IN FLIGHT, ordered as the reader chose: by attention (who waits on a person,
/// then who sits on claims), by freshness, or by machine or client and then freshness.
struct Row<'a> {
    session: &'a super::model::Session,
    group: Option<&'a str>,
    rank: i64,
}

impl<'a> Row<'a> {
    fn new(s: &'a super::model::Session, sort: Sort) -> Row<'a> {
        // milliseconds since the last progress, those that report none last
        let fresh = s.age_ms.map_or(i64::MAX / 4, |a| a as i64);
        let tier = if s.blocked.is_some() {
            0
        } else if s.stalled {
            1
        } else {
            2
        };
        let (group, rank) = match sort {
            Sort::Attention => (None, tier * (i64::MAX / 4) + fresh),
            Sort::Fresh => (None, fresh),
            Sort::Host => (Some(s.host.as_str()), fresh),
            Sort::Client => (Some(s.client.as_str()), fresh),
        };
        Row {
            session: s,
            group,
            rank,
        }
    }
}

impl crate::order::Ordered for Row<'_> {
    fn order_key(&self) -> crate::order::OrderKey<'_> {
        let key = crate::order::OrderKey::plain(&self.session.host, &self.session.id);
        crate::order::OrderKey {
            group: self.group,
            ..key
        }
        .ranked(self.rank)
    }
}

/// The first word of a summary.
fn first_word(s: &Value) -> String {
    text(s, "summary")
        .split(' ')
        .next()
        .unwrap_or("")
        .to_string()
}

/// What makes signals one line: minute (empty for a workflow's runs), source, kind, severity
/// and workflow.
type GroupKey = (String, String, String, String, String);

fn signals(m: &Overview, iw: usize) -> (String, Vec<String>) {
    let mon = obj(&m.sources.monitor);
    let sigs: &[Value] = mon
        .get("signals")
        .and_then(Value::as_array)
        .map_or(&[], Vec::as_slice);
    let newest = &sigs[sigs.len().saturating_sub(80)..];
    // one line for a run of one kind: the same kind in the same minute, and the repeated
    // runs of one workflow whatever their minutes
    let mut groups: Vec<(GroupKey, Vec<&Value>)> = Vec::new();
    for s in newest.iter().rev() {
        let src = s
            .get("source")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string();
        let t =
            count(s, "at").map_or_else(|| "??:??".to_string(), |a| minute(a)[11..16].to_string());
        let (minute_key, workflow) = if src == "github" {
            (String::new(), first_word(s))
        } else {
            (t.clone(), String::new())
        };
        let key = (
            minute_key,
            src,
            s.get("kind")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_string(),
            text(s, "severity").to_string(),
            workflow,
        );
        match groups.last_mut() {
            Some((k, members)) if *k == key => members.push(s),
            _ => groups.push((key, vec![s])),
        }
    }
    let mut lines = Vec::new();
    for ((_, src, kind, sev, _), members) in &groups {
        let t = count(members[0], "at")
            .map_or_else(|| "??:??".to_string(), |a| minute(a)[11..16].to_string());
        let mark = match sev.as_str() {
            "action" => "»",
            "attention" => "!",
            _ => "·",
        };
        let what = if members.len() == 1 {
            text(members[0], "summary").to_string()
        } else {
            let mut words: Vec<String> = members.iter().map(|s| first_word(s)).collect();
            words.dedup();
            format!("×{} {}", members.len(), words.join(", "))
        };
        let src6: String = src.chars().take(6).collect();
        lines.push(clip(&format!("{t} {mark} {src6:<6} {kind:<16} {what}"), iw));
    }
    if lines.is_empty() {
        lines.push("quiet".into());
    }
    let srcs: Vec<String> = mon
        .get("sources")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|x| format!("{} {}", text(x, "source"), text(x, "state")))
        .collect();
    (
        format!(
            "SIGNALS  last 60 min · {} for you · {}",
            mon.get("for_you").and_then(Value::as_u64).unwrap_or(0),
            srcs.join(" ")
        ),
        lines,
    )
}

fn sparklines(m: &Overview, iw: usize) -> (String, Vec<String>) {
    let spw = iw.saturating_sub(32).max(8);
    let mut lines = Vec::new();
    type Pick = fn(&super::model::Sample) -> &BTreeMap<String, Option<f64>>;
    let per_host: [(Pick, &str, &str, usize); 2] =
        [(|x| &x.load, "", "load", 1), (|x| &x.rtt, "ms", "rtt ", 0)];
    for (pick, unit, label, digits) in per_host {
        let hosts: std::collections::BTreeSet<&String> =
            m.history.iter().flat_map(|x| pick(x).keys()).collect();
        for h in hosts {
            let sv: Vec<Option<f64>> = m
                .history
                .iter()
                .map(|x| pick(x).get(h).copied().flatten())
                .collect();
            if sv[sv.len().saturating_sub(5)..].iter().all(Option::is_none) {
                continue;
            }
            let cs = sv
                .last()
                .copied()
                .flatten()
                .map_or_else(|| "—".to_string(), |v| format!("{v:.digits$}"));
            lines.push(format!(
                "{label} {} {} {cs:>6}{unit}",
                ljust(&clip(h, 12), 12),
                ljust(&spark(&sv, spw), spw)
            ));
        }
    }
    type Count = fn(&super::model::Sample) -> Option<u64>;
    let counts: [(Count, &str); 3] = [
        (|x| x.claims, "claims held"),
        (|x| x.prs, "open PRs"),
        (|x| x.rt_live, "linked rt"),
    ];
    for (pick, label) in counts {
        let sv: Vec<Option<f64>> = m
            .history
            .iter()
            .map(|x| pick(x).map(|v| v as f64))
            .collect();
        let cur = m
            .history
            .last()
            .and_then(pick)
            .map_or_else(|| "—".to_string(), |v| v.to_string());
        lines.push(format!(
            "{label:<17} {} {cur:>6}",
            ljust(&spark(&sv, spw), spw)
        ));
    }
    ("SPARKLINES  per host and per count".into(), lines)
}

fn coordination(m: &Overview, iw: usize) -> (String, Vec<String>) {
    let now = m.at;
    let days: Vec<u64> = (0..7u64)
        .map(|i| {
            let (from, to) = (
                now.saturating_sub(86_400 * (i + 1)),
                now.saturating_sub(86_400 * i),
            );
            m.sources
                .merges
                .iter()
                .filter(|t| from < **t && **t <= to)
                .count() as u64
        })
        .collect();
    let queued = list(&m.sources.queued);
    let oldest = queued
        .iter()
        .filter_map(|q| crate::peers::parse_rfc3339(text(q, "createdAt")))
        .min();
    let states = most_common(list(&m.sources.prs).iter().map(merge_state));
    let c = |k: &str| states.iter().find(|(s, _)| s == k).map_or(0, |(_, n)| *n);
    let ready = c("CLEAN") + c("UNSTABLE") + c("BLOCKED");
    let stalled = m.sessions.iter().filter(|s| s.stalled).count();
    let st = m.state();
    let mut sparkline: Vec<Option<f64>> = days.iter().map(|d| Some(*d as f64)).collect();
    sparkline.reverse();
    let mut lines = vec![
        format!(
            "landed   {} in 24 h, {} in 7 days   {}",
            days[0],
            days.iter().sum::<u64>(),
            spark(&sparkline, 7)
        ),
        format!(
            "PRs      {} in conflict, {ready} mergeable, {} clean",
            c("DIRTY"),
            c("CLEAN")
        ),
        format!(
            "CI queue {} waiting{}",
            queued.len(),
            oldest.map_or_else(String::new, |t| format!(
                ", oldest {}",
                ago(now.saturating_sub(t) as f64 * 1000.0)
            ))
        ),
        format!(
            "people   {} sessions, {stalled} stalled, {} reviews and {} handovers waiting",
            m.sessions.len(),
            items(st, "open_reviews").len(),
            items(st, "untaken_handovers").len()
        ),
    ];
    lines = lines.iter().map(|x| clip(x, iw)).collect();
    if m.sources.coordination.is_empty() {
        lines.push("· the coordinator has done nothing yet".into());
    }
    for x in m.sources.coordination.iter().rev() {
        lines.push(clip(&format!("· {x}"), iw));
    }
    (
        "COORDINATION  flow and the coordinator's acts".into(),
        lines,
    )
}

/// A warning's name: its first two words, three when the second is a number.
fn warning_name(t: &str) -> String {
    let w: Vec<&str> = t
        .split_whitespace()
        .map(|x| x.trim_end_matches(':'))
        .collect();
    let n = if w.len() > 2 && w[1].chars().all(|c| c.is_ascii_digit()) {
        3
    } else {
        2
    };
    w[..w.len().min(n)].join(" ")
}

fn now(m: &Overview, iw: usize, rows: usize) -> (String, Vec<String>) {
    let mut lines: Vec<String> = m
        .alerts
        .iter()
        .filter(|a| a.severity == Severity::Critical)
        .map(|a| clip(&format!("{}  {}", a.severity.mark(), a.text), iw))
        .collect();
    let warn: Vec<String> = m
        .alerts
        .iter()
        .filter(|a| a.severity == Severity::Warning)
        .map(|a| warning_name(&a.text))
        .collect();
    if !warn.is_empty() {
        lines.push(clip(
            &format!(
                "{}  {} warnings: {}",
                Severity::Warning.mark(),
                warn.len(),
                warn.join(" · ")
            ),
            iw,
        ));
    }
    if lines.is_empty() {
        lines.push("● all clear: nothing critical, no warnings".into());
    }
    let recent: Vec<String> = m
        .changes
        .iter()
        .rev()
        .take(40)
        .map(|c| clip(&c[11..], iw))
        .collect();
    let room = rows.saturating_sub(lines.len()).max(1);
    if recent.is_empty() {
        lines.push("· no changes recorded yet: they appear here from the next minute".into());
    }
    lines.extend(recent.into_iter().take(room));
    (
        format!(
            "NOW  {} · {} changes in 10 min · key 2 lists every finding",
            m.health.verdict(),
            m.changes_10m
        ),
        lines,
    )
}

fn changes(m: &Overview, iw: usize) -> (String, Vec<String>) {
    let mut lines: Vec<String> = m.changes.iter().rev().map(|c| clip(&c[11..], iw)).collect();
    if lines.is_empty() {
        lines.push("· nothing recorded yet".into());
    }
    (
        format!("CHANGES  {} recorded · newest first", m.changes.len()),
        lines,
    )
}

fn blackboard(m: &Overview, iw: usize) -> (String, Vec<String>) {
    let Some(b) = &m.sources.blackboard else {
        return (
            "BLACKBOARD  majordomus blackboard did not answer".into(),
            vec!["—".into()],
        );
    };
    let boards = items(b, "boards");
    let standing = most_common(boards.iter().map(|x| {
        x.get("standing")
            .and_then(Value::as_str)
            .unwrap_or("?")
            .to_string()
    }));
    let om = b.get("omitted").cloned().unwrap_or(Value::Null);
    let workers = items(b, "workers");
    let presence = most_common(workers.iter().map(|w| text(w, "presence").to_string()));
    let p = |k: &str| presence.iter().find(|(x, _)| x == k).map_or(0, |(_, n)| *n);
    let complete = b.get("complete") == Some(&Value::Bool(true));
    let mut lines = vec![
        clip(
            &format!(
                "{} · {} checkouts: {}",
                if complete {
                    "✓ complete"
                } else {
                    "✗ incomplete"
                },
                boards.len(),
                standing
                    .iter()
                    .map(|(k, n)| format!("{n} {k}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ),
            iw,
        ),
        clip(
            &format!(
                "workers {} active · {} departed · {} absent · {} stale",
                p("active"),
                p("departed"),
                count(&om, "absent").unwrap_or(0),
                count(&om, "stale").unwrap_or(0)
            ),
            iw,
        ),
        clip(
            &format!(
                "claims meet {}× · reviews {} · handovers {} · records {}",
                count(b, "conflicts_total").unwrap_or(0),
                items(b, "reviews").len(),
                items(b, "handovers").len(),
                count(b, "records_total").unwrap_or(0)
            ),
            iw,
        ),
    ];
    let by_machine = most_common(workers.iter().map(|w| {
        let mid: String = text(w, "machine").chars().take(8).collect();
        let nid = (!mid.is_empty())
            .then(|| m.names.keys().find(|k| k.starts_with(&mid)))
            .flatten();
        match nid {
            Some(n) => m.hn(n),
            None if !text(w, "origin").is_empty() => text(w, "origin").to_string(),
            None => "?".to_string(),
        }
    }));
    let mx = by_machine.iter().map(|(_, n)| *n).max().unwrap_or(1);
    lines.extend(bars(&by_machine[..by_machine.len().min(5)], mx, iw, 15));
    for x in boards {
        let here = x.get("this_checkout") == Some(&Value::Bool(true));
        let name = if here {
            std::path::Path::new(text(x, "worktree"))
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            x.get("branch")
                .and_then(Value::as_str)
                .unwrap_or("?")
                .to_string()
        };
        lines.push(clip(
            &format!(
                "{} {:<9} {name}",
                if here { "▪" } else { "·" },
                x.get("standing").and_then(Value::as_str).unwrap_or("?")
            ),
            iw,
        ));
    }
    (
        "BLACKBOARD  who works on what, every checkout and machine".into(),
        lines,
    )
}

/// The header's two lines, `inner` cells each: the verdict and the time, then the tiles of
/// the counts that matter. The frame around them is the renderer's.
pub fn header_lines(m: &Overview, inner: usize, tags: &[String]) -> [String; 2] {
    let status = obj(&m.sources.status);
    let provs: Vec<String> = status
        .get("providers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|p| {
            format!(
                "{} {}",
                p.get("id").and_then(Value::as_str).unwrap_or("?"),
                if text(p, "state") == "running" {
                    "●"
                } else {
                    "○"
                }
            )
        })
        .collect();
    let active = obj(&m.sources.peers).get("active") == Some(&Value::Bool(true));
    let stamp = crate::peers::rfc3339(std::time::UNIX_EPOCH + std::time::Duration::from_secs(m.at));
    let mut l1 = format!(
        " ◆ MAJORDOMUS MESH MONITOR   {}   mesh {}   {} {}Z   {} changes in 10 min   collect {:.1}s",
        m.health.verdict(),
        if active { "ACTIVE" } else { "DOWN" },
        &stamp[..10],
        &stamp[11..19],
        m.changes_10m,
        m.sources.elapsed
    );
    if !tags.is_empty() {
        l1.push_str(&format!("   {}", tags.join("  ")));
    }
    let l1r = format!("{} ", provs.join("  "));
    let st = m.state();
    let cl = st.get("claims").cloned().unwrap_or(Value::Null);
    let g = m.sources.git.clone().unwrap_or_default();
    let tallies = status.get("tallies").cloned().unwrap_or(Value::Null);
    let more = |k: &str| count(st, k).unwrap_or(0);
    let idle = m.sessions.iter().filter(|s| s.idle).count();
    let present: usize = m.present.values().map(Vec::len).sum();
    let snap = m.history.last().cloned().unwrap_or_default();
    // the trunk's tile is named as the trunk is: MAIN, MASTER, ...
    let trunk = m.sources.trunk().to_uppercase();
    let tiles: Vec<(&str, String)> = vec![
        ("MACHINES", m.machines.len().to_string()),
        ("SESSIONS", format!("{}·{idle}z", m.sessions.len() - idle)),
        (
            "CLAIMS",
            count(&cl, "held").map_or_else(|| "—".to_string(), |n| n.to_string()),
        ),
        (
            "FOR YOU",
            obj(&m.sources.monitor)
                .get("for_you")
                .and_then(Value::as_u64)
                .unwrap_or(0)
                .to_string(),
        ),
        ("CI", snap.runs_active.unwrap_or(0).to_string()),
        ("PRs", list(&m.sources.prs).len().to_string()),
        (
            trunk.as_str(),
            if g.sha.is_empty() {
                "?·?".to_string()
            } else {
                format!(
                    "{}·{}",
                    g.sha,
                    ago(m.at.saturating_sub(g.at) as f64 * 1000.0)
                )
            },
        ),
        (
            "RELEASE",
            format!(
                "{}+{}",
                if g.tag.is_empty() { "?" } else { &g.tag },
                g.since_tag
                    .map_or_else(|| "?".to_string(), |n| n.to_string())
            ),
        ),
        (
            "RUNTIMES",
            format!(
                "{present}/{}",
                count(&tallies, "nodes").map_or_else(|| "?".to_string(), |n| n.to_string())
            ),
        ),
        ("LINKED", snap.rt_live.unwrap_or(0).to_string()),
        (
            "REVIEWS",
            (items(st, "open_reviews").len() as u64 + more("open_reviews_not_listed")).to_string(),
        ),
        (
            "HANDOVERS",
            (items(st, "untaken_handovers").len() as u64 + more("untaken_handovers_not_listed"))
                .to_string(),
        ),
        (
            "EVENTS/min",
            m.rate().map_or_else(|| "—".to_string(), short),
        ),
    ];
    let mut l2 = String::new();
    for (k, v) in tiles {
        let part = format!("{}{k} {v}", if l2.is_empty() { " " } else { " │ " });
        if cells(&l2) + cells(&part) > inner {
            break;
        }
        l2.push_str(&part);
    }
    if cells(&l1) + cells(&l1r) <= inner {
        l1 = format!("{}{l1r}", ljust(&l1, inner - cells(&l1r)));
    }
    [
        super::draw::fit(&clip(&l1, inner), inner),
        super::draw::fit(&l2, inner),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::model::tests::overview;
    use super::super::model::{Collection, HostStats, Options, Overview, Session};
    use super::super::store::Store;
    use super::*;

    fn all(m: &Overview, view: &View, key: char) -> String {
        let (t, ls) = panel(m, view, key, 150, 3);
        format!("{t}\n{}", ls.join("\n"))
    }

    #[test]
    fn small_helpers_and_orders() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(thousands(123), "123");
        assert_eq!(warning_name("load   bravo: 25.0 on 8 cores"), "load bravo");
        assert_eq!(
            warning_name("stalled 1 sessions hold"),
            "stalled 1 sessions"
        );
        assert_eq!(warning_name("x"), "x");
        assert_eq!(Sort::Client.next(), Sort::Attention);
        assert_eq!(Sort::Fresh.name(), "fresh");
    }

    #[test]
    fn every_panel_reads_the_fixture() {
        let m = overview();
        let v = View::default();
        let text = |k| all(&m, &v, k);
        assert!(text('1').contains("⚠ key refused"), "{}", text('1'));
        assert!(text('1').contains("tailnet offline 1: foxtrot"));
        assert!(text('2').contains("■ CRIT  ci     master failed"));
        assert!(text('3').contains("tx   1,200"), "{}", text('3'));
        assert!(text('3').contains("refused stale 3 · version 1"));
        assert!(text('4').contains("mesh events / min · now —"));
        assert!(text('5').contains("by client"));
        assert!(text('6').contains("handover feature/handed I0001 from c3"));
        let gh = text('7');
        assert!(
            gh.contains("open PRs")
                && gh.contains("✗ci run 0 60m ago")
                && gh.contains("in_progress"),
            "{gh}"
        );
        assert!(text('8').contains("z alpha"), "{}", text('8'));
        let sig = text('9');
        assert!(
            sig.contains("×3 telemetry") && sig.contains("×2 board-p9, board-p8"),
            "{sig}"
        );
        assert!(text('0').contains("claims held"));
        let k = text('k');
        assert!(
            k.contains("landed   ")
                && k.contains("CI queue 1 waiting, oldest")
                && k.contains("· 12:00 landed #3400"),
            "{k}"
        );
        let now = text('n');
        assert!(now.contains("■ CRIT") && now.contains("warnings:"), "{now}");
        assert!(now.contains("· no changes recorded yet"), "{now}");
        assert!(text('h').contains("· nothing recorded yet"));
        let a = text('a');
        assert!(
            a.starts_with("[a] AUTOMATION")
                && a.contains("runners  2/3 online · 1 busy · 1 runs queued")
                && a.contains("● bravo-1      busy     large")
                && a.contains("● bravo-2      idle")
                && a.contains("○ delta-1      offline  gpu")
                && a.contains("MCP      1 servers on this machine: 101 majordomus-cli")
                && a.contains("decisions 2 recorded, newest first")
                && a.contains(
                    "  · 2026-12-02 — The aggregate ci job runs on the self-hosted runners"
                ),
            "{a}"
        );
        assert!(
            !a.contains("self-hosted,"),
            "GitHub's own labels are left out: {a}"
        );
        let b = text('b');
        assert!(
            b.contains("✗ incomplete")
                && b.contains("workers 2 active · 1 departed · 1 absent · 2 stale"),
            "{b}"
        );
        assert!(
            b.contains("▪ ok") && b.contains("· unreachable feature/example"),
            "{b}"
        );
    }

    #[test]
    fn work_is_filtered_and_ordered_as_asked() {
        let m = overview();
        for sort in [Sort::Attention, Sort::Fresh, Sort::Host, Sort::Client] {
            let v = View {
                host: Some("alpha".into()),
                sort,
            };
            let w = all(&m, &v, '8');
            assert!(
                w.contains(&format!("sort {}", sort.name())) && w.contains("host alpha"),
                "{w}"
            );
            assert!(!w.contains("  c3 "), "{w}");
        }
        let w = all(&m, &View::default(), '8');
        let first = w.lines().nth(3).unwrap_or("");
        assert!(
            first.starts_with('!'),
            "who waits on a person comes first: {w}"
        );
    }

    #[test]
    fn panels_with_nothing_to_show_say_so() {
        let empty = Overview::derive(
            Collection::default(),
            &Options::default(),
            &Store::default(),
        );
        let v = View::default();
        assert!(all(&empty, &v, 'b').contains("did not answer"));
        let a = all(&empty, &v, 'a');
        assert!(
            a.contains("runners  did not answer · 0 runs queued")
                && a.contains("MCP      not read on this machine")
                && a.contains("decisions did not answer"),
            "{a}"
        );
        let mut none = empty.clone();
        none.sources.runners = Some(serde_json::json!([]));
        none.sources.mcp = Some(vec![]);
        none.sources.decisions = Some(vec![]);
        let a = all(&none, &v, 'a');
        assert!(
            a.contains("runners  none self-hosted · 0 runs queued")
                && a.contains("MCP      0 servers on this machine\n")
                && a.contains("decisions none recorded"),
            "{a}"
        );
        assert!(all(&empty, &v, '9').contains("quiet"));
        assert!(all(&empty, &v, 'k').contains("the coordinator has done nothing yet"));
        assert!(all(&empty, &v, '2').contains("source peers did not answer"));
        assert!(
            all(&empty, &v, '4').contains("no samples yet") || all(&empty, &v, '4').contains("┤")
        );
        let mut quiet = empty.clone();
        quiet.alerts.clear();
        quiet.changes = vec!["2026-12-04 12:00 + released v1.5.0".into()];
        let now = all(&quiet, &v, 'n');
        assert!(
            now.contains("● all clear") && now.contains("12:00 + released v1.5.0"),
            "{now}"
        );
        assert!(all(&quiet, &v, 'h').contains("1 recorded"));
        assert!(all(&quiet, &v, '2').contains("● all clear"));
        // a machine whose load is known without its cores, and one the tailnet sees offline
        let mut m = overview();
        let alpha = m.local_node.clone().unwrap();
        m.host_stats.insert(
            alpha,
            HostStats {
                load: Some(1.5),
                ..HostStats::default()
            },
        );
        let foxtrot = m.machines[0].clone();
        m.names.insert("f0".into(), "foxtrot".into());
        m.machines.push(super::super::model::Machine {
            node: "f0".into(),
            host: "foxtrot".into(),
            ..foxtrot
        });
        m.sessions.push(Session {
            host: "zz".into(),
            intent: "x".into(),
            ..Session::default()
        });
        let p = all(&m, &v, '1');
        assert!(p.contains("········   1.5/?"), "{p}");
        assert!(p.contains("⚠ tailnet offline"), "{p}");
        assert!(p.contains("⚠ no probe"), "{p}");
        // a header too narrow for its tiles keeps the ones that fit
        let h = header_lines(&m, 58, &["PAUSED".into()]);
        assert!(h.iter().all(|l| crate::environment::text::width(l) == 58));
    }

    #[test]
    fn every_panel_has_its_other_side() {
        let v = View::default();
        let empty = Overview::derive(
            Collection::default(),
            &Options::default(),
            &Store::default(),
        );
        let net = all(&empty, &v, '3');
        assert!(
            net.contains("nodes ? · trusted ?") && !net.contains("refused"),
            "{net}"
        );
        let mut m = overview();
        m.machines[0].versions = vec![("1.4.0".into(), 2)];
        m.machines[1].versions.clear();
        m.node_versions.remove(&m.machines[1].node.clone());
        m.sources.runs = Some(serde_json::json!([{"status": "completed", "name": "x"}]));
        m.trunk_runs = vec![super::super::model::TrunkRun {
            name: "ci".into(),
            conclusion: "failure".into(),
            id: 7,
            at: None,
        }];
        m.sources.monitor = Some(
            serde_json::json!({"signals": [{"source": "mesh", "kind": "k"}, {"source": "mesh", "kind": "k"}]}),
        );
        m.sources.blackboard = Some(serde_json::json!({"complete": true}));
        let host = m.history[0]
            .load
            .keys()
            .next()
            .cloned()
            .unwrap_or_else(|| "alpha".into());
        m.history = vec![
            super::super::model::Sample {
                load: [(host.clone(), Some(1.0))].into(),
                ..Default::default()
            },
            super::super::model::Sample {
                load: [(host, None)].into(),
                ..Default::default()
            },
        ];
        assert!(all(&m, &v, '1').contains("1.4.0×2"));
        assert!(all(&m, &v, '1').contains(" —  "), "{}", all(&m, &v, '1'));
        let gh = all(&m, &v, '7');
        assert!(gh.contains("✗ci run 7 ? ago") && gh.contains("?  "), "{gh}");
        assert!(
            all(&m, &v, '9').contains("??:?? · mesh   k                ×2"),
            "{}",
            all(&m, &v, '9')
        );
        assert!(all(&m, &v, '0').contains("—"), "{}", all(&m, &v, '0'));
        assert!(all(&m, &v, 'b').contains("✓ complete"));
    }
}
