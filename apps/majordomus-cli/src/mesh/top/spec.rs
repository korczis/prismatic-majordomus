//! The registry of the terminal surface: its panels, its screens and its keys, declared once
//! (ADR 0245). Everything a reader is told about them — the tab bar and its badges, the
//! footer, the help, which key zooms what — is derived from these tables, so a panel or a
//! screen added here is reachable, zoomable and documented at once.

use super::model::{list, Overview, Severity};

/// One panel: the key that zooms it, its name, how much it matters when space is short and
/// its tone in the design.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PanelSpec {
    /// The key that zooms it, shown in its title.
    pub key: char,
    /// Its name, lowercase, as the help spells it.
    pub id: &'static str,
    /// What it shows, in a few words, for the help.
    pub about: &'static str,
    /// Lower is more important: a small screen drops the highest first.
    pub priority: u8,
    /// The fewest rows it is drawn in, frame included, on a screen of columns.
    pub min: u16,
}

/// Every panel, in the order the help names them.
pub const PANELS: [PanelSpec; 15] = [
    PanelSpec {
        key: '1',
        id: "machines",
        about: "every machine: load, memory, disk, runtimes",
        priority: 1,
        min: 4,
    },
    PanelSpec {
        key: '2',
        id: "health",
        about: "the findings, worst first",
        priority: 0,
        min: 4,
    },
    PanelSpec {
        key: '3',
        id: "network",
        about: "tailnet, delay and the mesh's transports",
        priority: 9,
        min: 3,
    },
    PanelSpec {
        key: '4',
        id: "trends",
        about: "counts a minute apart, as column charts",
        priority: 8,
        min: 5,
    },
    PanelSpec {
        key: '5',
        id: "sessions",
        about: "sessions by machine and client",
        priority: 6,
        min: 3,
    },
    PanelSpec {
        key: '6',
        id: "cooperation",
        about: "claims, reviews and handovers",
        priority: 5,
        min: 3,
    },
    PanelSpec {
        key: '7',
        id: "github",
        about: "pull requests and CI runs",
        priority: 4,
        min: 3,
    },
    PanelSpec {
        key: '8',
        id: "work",
        about: "work in flight, by attention",
        priority: 2,
        min: 4,
    },
    PanelSpec {
        key: '9',
        id: "signals",
        about: "master's runs and the release",
        priority: 7,
        min: 3,
    },
    PanelSpec {
        key: '0',
        id: "sparklines",
        about: "every series as a sparkline",
        priority: 10,
        min: 3,
    },
    PanelSpec {
        key: 'k',
        id: "coordination",
        about: "who coordinates, and what waits",
        priority: 3,
        min: 3,
    },
    PanelSpec {
        key: 'n',
        id: "now",
        about: "the NOW strip: what changed this minute",
        priority: 0,
        min: 3,
    },
    PanelSpec {
        key: 'h',
        id: "changes",
        about: "the log of what changed",
        priority: 3,
        min: 3,
    },
    PanelSpec {
        key: 'b',
        id: "blackboard",
        about: "who works on what, now",
        priority: 1,
        min: 3,
    },
    PanelSpec {
        key: 'a',
        id: "automation",
        about: "CI runners and the queue, MCP servers, decisions",
        priority: 4,
        min: 3,
    },
];

/// The panel a key zooms.
pub fn panel(key: char) -> Option<&'static PanelSpec> {
    PANELS.iter().find(|p| p.key == key)
}

/// One screen: a tab of the watching page and the panels it is composed of. The overview is
/// the tuned grid of every panel; every other screen sets its panels in columns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenSpec {
    /// Its name in the tab bar.
    pub title: &'static str,
    /// Its panels by key, most important first; empty for the overview grid.
    pub panels: &'static [char],
}

/// Every screen, in tab order.
pub const SCREENS: [ScreenSpec; 5] = [
    ScreenSpec {
        title: "Overview",
        panels: &[],
    },
    ScreenSpec {
        title: "Machines",
        panels: &['1', '3', '0', '4'],
    },
    ScreenSpec {
        title: "Work",
        panels: &['8', 'b', 'k', '5'],
    },
    ScreenSpec {
        title: "GitHub",
        panels: &['7', 'a', '6', 'h'],
    },
    ScreenSpec {
        title: "Signals",
        panels: &['2', 'n', '9'],
    },
];

/// What a screen's tab carries beside its title: a count and how serious its worst part is.
pub fn badge(i: usize, m: &Overview) -> (String, Severity) {
    let worst = |area: &[&str]| {
        m.alerts
            .iter()
            .filter(|a| area.is_empty() || area.iter().any(|w| a.text.starts_with(w)))
            .map(|a| a.severity)
            .max()
            .unwrap_or_default()
    };
    match i {
        0 => (m.alerts.len().to_string(), m.health),
        1 => (
            m.machines.len().to_string(),
            worst(&["disk", "load", "memory", "absent", "probe"]),
        ),
        2 => (
            m.sessions.len().to_string(),
            worst(&["blocked", "stalled", "board", "claims"]),
        ),
        3 => (
            list(&m.sources.prs).len().to_string(),
            worst(&["ci", "github", "runner"]),
        ),
        _ => (m.alerts.len().to_string(), m.health),
    }
}

/// One binding of the keymap: the keys as the help spells them and what they do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeySpec {
    /// The keys, as the help and the footer spell them.
    pub keys: &'static str,
    /// The word the footer shows.
    pub short: &'static str,
    /// What the help says it does.
    pub does: &'static str,
}

/// The keys of the watching page, besides the panels' zoom keys.
pub const KEYMAP: [KeySpec; 10] = [
    KeySpec {
        keys: "Tab S-Tab",
        short: "screen",
        does: "the next or previous screen; F1-F5 or a click on its tab opens one",
    },
    KeySpec {
        keys: "g Esc",
        short: "grid",
        does: "back to the screen from a zoom or the help",
    },
    KeySpec {
        keys: "Enter",
        short: "zoom",
        does: "zoom the first panel of the screen",
    },
    KeySpec {
        keys: "r",
        short: "refresh",
        does: "collect now",
    },
    KeySpec {
        keys: "p",
        short: "pause",
        does: "pause or resume the automatic refresh",
    },
    KeySpec {
        keys: "c",
        short: "colour",
        does: "colours on or off",
    },
    KeySpec {
        keys: "f",
        short: "host",
        does: "filter WORK by machine, cycling through them and back to all",
    },
    KeySpec {
        keys: "s",
        short: "sort",
        does: "sort WORK: attention (! blocked, ~ stalled on claims), freshness, host, client",
    },
    KeySpec {
        keys: "?",
        short: "help",
        does: "this help",
    },
    KeySpec {
        keys: "q",
        short: "quit",
        does: "quit; Ctrl-C too",
    },
];

/// The zoom keys as one word: the digits as a range, the letters one by one.
fn zoom_keys() -> String {
    let keys: Vec<char> = PANELS.iter().map(|p| p.key).collect();
    keys_word(&keys)
}

/// `keys` as one word: the digits but 0 as a range, `/0` when 0 is one of them, then the
/// letters one by one.
fn keys_word(keys: &[char]) -> String {
    let digits: Vec<char> = keys.iter().copied().filter(char::is_ascii_digit).collect();
    let letters: Vec<String> = keys
        .iter()
        .copied()
        .filter(|k| !k.is_ascii_digit())
        .map(String::from)
        .collect();
    let nonzero = || digits.iter().copied().filter(|d| *d != '0');
    let ends: Vec<String> = [nonzero().min(), nonzero().max()]
        .into_iter()
        .flatten()
        .map(String::from)
        .collect();
    let mut out = ends.join("-");
    if digits.contains(&'0') {
        out.push_str("/0");
    }
    format!("{out} {}", letters.join(" "))
}

/// The footer of the watching page.
pub fn footer() -> String {
    let mut parts = vec![format!("{} zoom", zoom_keys())];
    parts.extend(KEYMAP.iter().filter(|k| k.keys != "Enter").map(|k| {
        format!(
            "{} {}",
            k.keys.split(' ').next().unwrap_or(k.keys).to_lowercase(),
            k.short
        )
    }));
    parts.join("  ")
}

/// What `?` shows: every key and every panel, then how the findings are judged.
pub fn help() -> Vec<String> {
    let mut out: Vec<String> = KEYMAP
        .iter()
        .map(|k| format!("{:<10}{}", k.keys, k.does))
        .collect();
    out.push(String::new());
    out.push("Panels (their key zooms them; again returns):".into());
    out.extend(
        PANELS
            .iter()
            .map(|p| format!("{:<10}{:<13}{}", p.key, p.id, p.about)),
    );
    out.push(String::new());
    let screens: Vec<&str> = SCREENS.iter().map(|s| s.title).collect();
    out.push(format!("Screens: {}", screens.join(" · ")));
    out.extend(
        [
            "",
            "Health: ■ critical (a workflow's newest run on the trunk failed, runs queued and no",
            "runner online, conflicted claims, disk < 10 GiB, load > 2.5x cores), ▲ degraded (disk",
            "< 35 GiB, load > 1.2x cores, memory >= 90%, a machine with no present runtime, a probe",
            "that failed, a runner not online, a blocked session, sessions sitting on claims for 30",
            "min, a silent source, an incomplete blackboard, the trunk still for 3 h), · info",
            "(expired or superseded runtimes, releases older than the last tag, suspended claims,",
            "task sessions idle for a day).",
            "",
            "Sources: majordomus mesh peers/nodes/status/state, monitor, blackboard and decision",
            "list, gh, git, tailscale, ps, this machine's counters, and a batch-mode ssh probe of",
            "every online machine. The trunk is derived: MESHMON_TRUNK, origin/HEAD, else GitHub.",
            "The page is `majordomus mesh top`; its model is the capability mesh.overview.",
        ]
        .map(String::from),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_key_is_one_panels_and_every_screen_names_known_panels() {
        let mut keys: Vec<char> = PANELS.iter().map(|p| p.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), PANELS.len(), "a key zooms one panel");
        for s in SCREENS {
            assert!(s.panels.iter().all(|k| panel(*k).is_some()), "{}", s.title);
        }
        assert!(panel('x').is_none());
        assert_eq!(panel('b').map(|p| p.id), Some("blackboard"));
        assert_eq!(panel('a').map(|p| p.id), Some("automation"));
    }

    #[test]
    fn every_panel_is_a_zoom_of_the_command_line_and_no_other() {
        use clap::ValueEnum;
        for p in PANELS {
            let v = crate::cli::MeshTopPanel::from_str(&p.key.to_string(), false);
            assert_eq!(v.map(crate::cli::MeshTopPanel::key), Ok(p.key), "{}", p.id);
        }
        assert_eq!(
            crate::cli::MeshTopPanel::value_variants().len(),
            PANELS.len()
        );
    }

    #[test]
    fn the_footer_and_the_help_are_derived_from_the_tables() {
        let f = footer();
        assert!(f.starts_with("1-9/0 k n h b a zoom"), "{f}");
        assert!(f.ends_with("q quit"), "{f}");
        let h = help();
        for p in PANELS {
            assert!(h.iter().any(|l| l.contains(p.id)), "{}", p.id);
        }
        for k in KEYMAP {
            assert!(h.iter().any(|l| l.starts_with(k.keys)), "{}", k.keys);
        }
        assert!(h.iter().any(|l| l.contains("Overview · Machines")));
        // without a 0 the range stands alone; 0 alone is only `/0`
        assert_eq!(keys_word(&['1', '2', '3', 'k']), "1-3 k");
        assert_eq!(keys_word(&['0', 'a']), "/0 a");
    }

    #[test]
    fn a_badge_counts_and_takes_the_worst_finding_of_its_screen() {
        use super::super::model::Alert;
        let m = Overview {
            alerts: vec![
                Alert {
                    severity: Severity::Warning,
                    text: "disk alpha".into(),
                },
                Alert {
                    severity: Severity::Critical,
                    text: "ci master failed".into(),
                },
                Alert {
                    severity: Severity::Warning,
                    text: "runner r1 offline".into(),
                },
            ],
            health: Severity::Critical,
            ..Overview::default()
        };
        assert_eq!(badge(0, &m), ("3".into(), Severity::Critical));
        assert_eq!(badge(1, &m), ("0".into(), Severity::Warning));
        assert_eq!(badge(2, &m), ("0".into(), Severity::Info));
        assert_eq!(badge(3, &m), ("0".into(), Severity::Critical));
        assert_eq!(badge(4, &m).1, Severity::Critical);
    }
}
