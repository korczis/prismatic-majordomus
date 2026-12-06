//! The watching screen's state and its inputs, as a pure state machine: an input and the
//! state in, the new state and what the loop must do out (ADR 0245). Nothing here reads a
//! terminal, so every key, click and resize is tested without one; the loop that feeds it
//! is [`crate::commands::mesh_top`].

use ratatui::crossterm::event::{
    Event, KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEventKind,
};

use super::model::Overview;
use super::panels::View;
use super::render::{tab_at, Page};
use super::spec::{self, SCREENS};

/// What the screen shows, apart from the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ui {
    /// The screen of [`SCREENS`] shown.
    pub screen: usize,
    /// The panel zoomed to the whole body.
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
            screen: 0,
            zoom: None,
            colour: true,
            view: View::default(),
            help: false,
            paused: false,
        }
    }
}

impl Ui {
    /// The page this state draws, with the header's `tags`.
    pub fn page(&self, tags: Vec<String>) -> Page {
        Page {
            screen: self.screen,
            zoom: self.zoom,
            help: self.help,
            view: self.view.clone(),
            tags,
            tabs: true,
            footer: true,
        }
    }

    fn show(&mut self, screen: usize) {
        self.screen = screen % SCREENS.len();
        self.zoom = None;
        self.help = false;
    }
}

/// What the loop does after an input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Nothing: the input means nothing here.
    Ignore,
    /// Draw the page again.
    Redraw,
    /// Draw the page again with the screen's entrance effect.
    Switch,
    /// Collect now, then draw.
    Refresh,
    /// Give the terminal back and stop, as Ctrl-Z does.
    Suspend,
    /// Leave.
    Quit,
}

/// Apply one terminal event; `hosts` are the machines WORK can be filtered by and `m` the
/// model drawn, which a click on the tab bar is measured against.
pub fn step(ui: &mut Ui, ev: &Event, hosts: &[String], m: Option<&Overview>) -> Effect {
    match ev {
        Event::Key(k) if k.kind != KeyEventKind::Release => key(ui, k, hosts),
        Event::Mouse(me) if me.kind == MouseEventKind::Down(MouseButton::Left) && me.row == 4 => {
            match m.and_then(|m| tab_at(m, me.column)) {
                Some(i) => {
                    ui.show(i);
                    Effect::Switch
                }
                None => Effect::Ignore,
            }
        }
        Event::Resize(..) => Effect::Redraw,
        _ => Effect::Ignore,
    }
}

/// Apply one key.
fn key(ui: &mut Ui, k: &KeyEvent, hosts: &[String]) -> Effect {
    let ctrl = k.modifiers.contains(KeyModifiers::CONTROL);
    match k.code {
        KeyCode::Char('c') if ctrl => Effect::Quit,
        KeyCode::Char('z') if ctrl => Effect::Suspend,
        KeyCode::Esc | KeyCode::Char('g') => {
            ui.zoom = None;
            ui.help = false;
            Effect::Redraw
        }
        KeyCode::Tab => {
            ui.show(ui.screen + 1);
            Effect::Switch
        }
        KeyCode::BackTab => {
            ui.show(ui.screen + SCREENS.len() - 1);
            Effect::Switch
        }
        KeyCode::F(n) if usize::from(n) >= 1 && usize::from(n) <= SCREENS.len() => {
            ui.show(usize::from(n) - 1);
            Effect::Switch
        }
        KeyCode::Enter => {
            let first = SCREENS[ui.screen].panels.first().copied().unwrap_or('n');
            ui.zoom = if ui.zoom.is_some() { None } else { Some(first) };
            ui.help = false;
            Effect::Redraw
        }
        KeyCode::Char(c) => char_key(ui, c, hosts),
        _ => Effect::Ignore,
    }
}

/// Apply one printable key.
fn char_key(ui: &mut Ui, c: char, hosts: &[String]) -> Effect {
    match c {
        'q' => Effect::Quit,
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
        k if spec::panel(k).is_some() => {
            ui.zoom = if ui.zoom == Some(k) { None } else { Some(k) };
            ui.help = false;
            Effect::Redraw
        }
        _ => Effect::Ignore,
    }
}

#[cfg(test)]
mod tests {
    use super::super::model::tests::overview;
    use super::super::panels::Sort;
    use super::*;
    use ratatui::crossterm::event::{KeyEventState, MouseEvent};

    fn press(ui: &mut Ui, code: KeyCode, mods: KeyModifiers) -> Effect {
        let ev = Event::Key(KeyEvent {
            code,
            modifiers: mods,
            kind: KeyEventKind::Press,
            state: KeyEventState::NONE,
        });
        step(ui, &ev, &["alpha".into(), "bravo".into()], None)
    }

    fn ch(ui: &mut Ui, c: char) -> Effect {
        press(ui, KeyCode::Char(c), KeyModifiers::NONE)
    }

    #[test]
    fn a_panel_key_zooms_and_again_returns() {
        let mut ui = Ui::default();
        for p in spec::PANELS {
            assert_eq!(ch(&mut ui, p.key), Effect::Redraw);
            assert_eq!(ui.zoom, Some(p.key));
            assert_eq!(ch(&mut ui, p.key), Effect::Redraw);
            assert_eq!(ui.zoom, None);
        }
        ch(&mut ui, '3');
        assert_eq!(
            press(&mut ui, KeyCode::Esc, KeyModifiers::NONE),
            Effect::Redraw
        );
        assert_eq!(ui.zoom, None);
        assert_eq!(
            press(&mut ui, KeyCode::Enter, KeyModifiers::NONE),
            Effect::Redraw
        );
        assert_eq!(ui.zoom, Some('n'), "the overview's first panel");
        press(&mut ui, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(ui.zoom, None);
    }

    #[test]
    fn tabs_cycle_both_ways_and_a_function_key_opens_a_screen() {
        let mut ui = Ui::default();
        assert_eq!(
            press(&mut ui, KeyCode::Tab, KeyModifiers::NONE),
            Effect::Switch
        );
        assert_eq!(ui.screen, 1);
        press(&mut ui, KeyCode::Enter, KeyModifiers::NONE);
        assert_eq!(ui.zoom, Some('1'), "the machines screen's first panel");
        assert_eq!(
            press(&mut ui, KeyCode::BackTab, KeyModifiers::SHIFT),
            Effect::Switch
        );
        assert_eq!((ui.screen, ui.zoom), (0, None));
        press(&mut ui, KeyCode::BackTab, KeyModifiers::SHIFT);
        assert_eq!(ui.screen, SCREENS.len() - 1);
        assert_eq!(
            press(&mut ui, KeyCode::F(3), KeyModifiers::NONE),
            Effect::Switch
        );
        assert_eq!(ui.screen, 2);
        assert_eq!(
            press(&mut ui, KeyCode::F(9), KeyModifiers::NONE),
            Effect::Ignore
        );
        assert_eq!(ui.page(vec!["x".into()]).screen, 2);
    }

    #[test]
    fn every_other_key_does_what_the_help_says() {
        let mut ui = Ui::default();
        assert_eq!(ch(&mut ui, 'q'), Effect::Quit);
        assert_eq!(
            press(&mut ui, KeyCode::Char('c'), KeyModifiers::CONTROL),
            Effect::Quit
        );
        assert_eq!(
            press(&mut ui, KeyCode::Char('z'), KeyModifiers::CONTROL),
            Effect::Suspend
        );
        assert_eq!(ch(&mut ui, 'r'), Effect::Refresh);
        assert_eq!(ch(&mut ui, 'p'), Effect::Refresh);
        assert!(ui.paused);
        assert_eq!(ch(&mut ui, 'c'), Effect::Redraw);
        assert!(!ui.colour);
        assert_eq!(ch(&mut ui, 'f'), Effect::Redraw);
        assert_eq!(ui.view.host.as_deref(), Some("alpha"));
        ch(&mut ui, 'f');
        assert_eq!(ui.view.host.as_deref(), Some("bravo"));
        ch(&mut ui, 'f');
        assert_eq!(ui.view.host, None);
        assert_eq!(ch(&mut ui, 's'), Effect::Redraw);
        assert_eq!(ui.view.sort, Sort::Fresh);
        assert_eq!(ch(&mut ui, '?'), Effect::Redraw);
        assert!(ui.help);
        assert_eq!(ch(&mut ui, 'g'), Effect::Redraw);
        assert!(!ui.help);
        assert_eq!(ch(&mut ui, 'x'), Effect::Ignore);
        assert_eq!(
            press(&mut ui, KeyCode::Home, KeyModifiers::NONE),
            Effect::Ignore
        );
        let release = Event::Key(KeyEvent {
            code: KeyCode::Char('q'),
            modifiers: KeyModifiers::NONE,
            kind: KeyEventKind::Release,
            state: KeyEventState::NONE,
        });
        assert_eq!(step(&mut ui, &release, &[], None), Effect::Ignore);
        assert_eq!(
            step(&mut ui, &Event::Resize(80, 24), &[], None),
            Effect::Redraw
        );
        assert_eq!(
            step(&mut ui, &Event::FocusGained, &[], None),
            Effect::Ignore
        );
    }

    #[test]
    fn a_click_on_a_tab_opens_its_screen() {
        let m = overview();
        let mut ui = Ui::default();
        let click = |column: u16, row: u16| {
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column,
                row,
                modifiers: KeyModifiers::NONE,
            })
        };
        let mut x = 0;
        while tab_at(&m, x) == Some(0) {
            x += 1;
        }
        assert_eq!(
            step(&mut ui, &click(x + 1, 4), &[], Some(&m)),
            Effect::Switch
        );
        assert_eq!(ui.screen, 1);
        assert_eq!(step(&mut ui, &click(500, 4), &[], Some(&m)), Effect::Ignore);
        assert_eq!(step(&mut ui, &click(1, 9), &[], Some(&m)), Effect::Ignore);
    }
}
