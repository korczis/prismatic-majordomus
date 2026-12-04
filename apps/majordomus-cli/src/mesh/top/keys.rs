//! The keys of `mesh top --watch`, as a pure state machine: a key and the state of the screen
//! in, the new state and what the loop must do out. Nothing here reads a terminal, so every
//! key is tested without one.

use super::panels::{View, KEYS};

/// What the screen shows, apart from the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ui {
    /// The panel zoomed to the whole page.
    pub zoom: Option<char>,
    /// Whether the page is coloured.
    pub colour: bool,
    /// WORK's filter and order.
    pub view: View,
    /// Whether the help is shown.
    pub help: bool,
    /// Whether the automatic refresh is paused.
    pub paused: bool,
}

impl Default for Ui {
    fn default() -> Self {
        Ui {
            zoom: None,
            colour: true,
            view: View::default(),
            help: false,
            paused: false,
        }
    }
}

/// What the loop does after a key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Nothing: the key means nothing here.
    Ignore,
    /// Draw the page again.
    Redraw,
    /// Collect now, then draw.
    Refresh,
    /// Leave.
    Quit,
}

/// The footer of the watching page.
pub const FOOTER: &str =
    "1-9/0 k n h b zoom  g grid  r refresh  p pause  c colour  f host  s sort  ? help  q quit";

/// Apply the bytes one read returned; `hosts` are the machines WORK can be filtered by.
pub fn key(ui: &mut Ui, input: &[u8], hosts: &[String]) -> Effect {
    if input == b"\x1b" {
        ui.zoom = None;
        ui.help = false;
        return Effect::Redraw;
    }
    let Some(&k) = input.first() else {
        return Effect::Ignore;
    };
    let k = char::from(k);
    match k {
        'q' => Effect::Quit,
        'g' => {
            ui.zoom = None;
            ui.help = false;
            Effect::Redraw
        }
        'r' => Effect::Refresh,
        'p' => {
            ui.paused = !ui.paused;
            Effect::Refresh
        }
        'c' => {
            ui.colour = !ui.colour;
            Effect::Redraw
        }
        'f' => {
            let at = ui
                .view
                .host
                .as_ref()
                .and_then(|h| hosts.iter().position(|x| x == h));
            ui.view.host = match at {
                None => hosts.first().cloned(),
                Some(i) => hosts.get(i + 1).cloned(),
            };
            Effect::Redraw
        }
        's' => {
            ui.view.sort = ui.view.sort.next();
            Effect::Redraw
        }
        '?' => {
            ui.help = !ui.help;
            Effect::Redraw
        }
        k if KEYS.iter().any(|(p, _)| *p == k) => {
            ui.zoom = if ui.zoom == Some(k) { None } else { Some(k) };
            ui.help = false;
            Effect::Redraw
        }
        _ => Effect::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::super::panels::Sort;
    use super::*;

    fn press(ui: &mut Ui, k: &str) -> Effect {
        key(ui, k.as_bytes(), &["alpha".into(), "bravo".into()])
    }

    #[test]
    fn a_panel_key_zooms_and_again_returns() {
        let mut ui = Ui::default();
        for (k, _) in KEYS {
            assert_eq!(press(&mut ui, &k.to_string()), Effect::Redraw);
            assert_eq!(ui.zoom, Some(k));
            press(&mut ui, &k.to_string());
            assert_eq!(ui.zoom, None, "{k} again returns to the grid");
        }
    }

    #[test]
    fn g_and_escape_return_to_the_grid_and_close_the_help() {
        for k in ["g", "\x1b"] {
            let mut ui = Ui {
                zoom: Some('1'),
                help: true,
                ..Ui::default()
            };
            assert_eq!(press(&mut ui, k), Effect::Redraw);
            assert_eq!((ui.zoom, ui.help), (None, false));
        }
    }

    #[test]
    fn q_quits_and_r_refreshes() {
        let mut ui = Ui::default();
        assert_eq!(press(&mut ui, "q"), Effect::Quit);
        assert_eq!(press(&mut ui, "r"), Effect::Refresh);
        assert_eq!(ui, Ui::default(), "neither changes the screen");
    }

    #[test]
    fn p_pauses_and_resumes_and_collects_either_way() {
        let mut ui = Ui::default();
        assert_eq!(press(&mut ui, "p"), Effect::Refresh);
        assert!(ui.paused);
        assert_eq!(press(&mut ui, "p"), Effect::Refresh);
        assert!(!ui.paused);
    }

    #[test]
    fn c_turns_colour_off_and_on() {
        let mut ui = Ui::default();
        press(&mut ui, "c");
        assert!(!ui.colour);
        press(&mut ui, "c");
        assert!(ui.colour);
    }

    #[test]
    fn f_cycles_the_machines_and_back_to_all() {
        let mut ui = Ui::default();
        let mut seen = Vec::new();
        for _ in 0..3 {
            press(&mut ui, "f");
            seen.push(ui.view.host.clone());
        }
        assert_eq!(seen, [Some("alpha".into()), Some("bravo".into()), None]);
        ui.view.host = Some("gone".into());
        press(&mut ui, "f");
        assert_eq!(
            ui.view.host.as_deref(),
            Some("alpha"),
            "a machine that left: start over"
        );
    }

    #[test]
    fn s_cycles_every_order() {
        let mut ui = Ui::default();
        let mut seen = vec![ui.view.sort];
        for _ in 0..4 {
            press(&mut ui, "s");
            seen.push(ui.view.sort);
        }
        assert_eq!(
            seen,
            [
                Sort::Attention,
                Sort::Fresh,
                Sort::Host,
                Sort::Client,
                Sort::Attention
            ]
        );
    }

    #[test]
    fn question_mark_toggles_the_help_and_a_zoom_closes_it() {
        let mut ui = Ui::default();
        press(&mut ui, "?");
        assert!(ui.help);
        press(&mut ui, "2");
        assert!(!ui.help);
        press(&mut ui, "?");
        press(&mut ui, "?");
        assert!(!ui.help);
    }

    #[test]
    fn anything_else_is_ignored() {
        let mut ui = Ui::default();
        assert_eq!(press(&mut ui, "x"), Effect::Ignore);
        assert_eq!(press(&mut ui, ""), Effect::Ignore);
        assert_eq!(ui, Ui::default());
    }
}
