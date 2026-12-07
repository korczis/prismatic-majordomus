//! The colours of the terminal surface, taken from the design tokens (ADR 0245).
//!
//! Nothing here names a colour of its own: the status colours (`ok`, `warn`, `bad`, `info`),
//! the text roles (`fg`, `muted`, `faint`, `line`, `accent`) and the six tones are read from
//! the declaration compiled into the executable ([`DesignSystem::compiled`]) in its dark
//! theme, and the gradients are interpolated between them in Oklab. The colour depth is
//! decided once ([`Depth`]): every colour a widget asks for is reduced to it here, so a
//! widget never knows whether the terminal shows sixteen colours or sixteen million.

use colorgrad::{BlendMode, Gradient, GradientBuilder, LinearGradient};
use ratatui::style::{Color, Modifier, Style};
use termprofile::TermProfile;

use crate::design::DesignSystem;

/// How many colours the terminal shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Depth {
    /// Any RGB colour.
    True,
    /// The 256-colour palette.
    Ansi256,
    /// The sixteen named colours, chosen by meaning rather than by nearness.
    Ansi16,
    /// No colour at all: glyphs and weight carry the meaning.
    None,
}

impl Depth {
    /// The depth `COLORTERM` and `NO_COLOR` describe, for a page printed into a transcript.
    pub fn from_env(colorterm: Option<&str>, no_color: bool) -> Depth {
        if no_color {
            Depth::None
        } else if matches!(colorterm, Some("truecolor" | "24bit")) {
            Depth::True
        } else {
            Depth::Ansi256
        }
    }

    /// The depth of the terminal standard output is, detected once.
    pub fn detect() -> Depth {
        let settings = termprofile::DetectorSettings::new().enable_tmux_info(false);
        Depth::of(
            TermProfile::detect(&std::io::stdout(), settings),
            std::env::var_os("NO_COLOR").is_some(),
        )
    }

    /// The depth of a detected `profile`: a terminal nothing is known about is taken to show
    /// 256 colours unless `NO_COLOR` is set.
    fn of(profile: TermProfile, no_color: bool) -> Depth {
        match profile {
            TermProfile::TrueColor => Depth::True,
            TermProfile::Ansi256 => Depth::Ansi256,
            TermProfile::Ansi16 => Depth::Ansi16,
            TermProfile::NoColor | TermProfile::NoTty if no_color => Depth::None,
            TermProfile::NoColor | TermProfile::NoTty => Depth::Ansi256,
        }
    }
}

/// What a colour means; the sixteen-colour depth maps each meaning to a named colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    /// Healthy, done, present.
    Ok,
    /// Degraded, stale, needs attention.
    Warn,
    /// Failed, blocked, critical.
    Bad,
    /// Running, informational.
    Info,
    /// The strongest text.
    Fg,
    /// Labels and quiet text.
    Muted,
    /// Frames and fillers.
    Line,
    /// Titles.
    Accent,
    /// A tone by its index in [`TONES`].
    Tone(usize),
}

/// The tones the design system declares, in the order panels take them.
pub const TONES: [&str; 6] = ["blue", "violet", "green", "cyan", "orange", "rose"];

/// The colours of one terminal surface.
#[derive(Debug, Clone)]
pub struct Theme {
    /// The depth every colour is reduced to.
    pub depth: Depth,
    rgb: Vec<(Role, (u8, u8, u8))>,
    heat: LinearGradient,
    cool: LinearGradient,
}

/// The design's colour `name` (a palette entry, a role, a status or a tone) in the dark theme.
fn token(ds: &DesignSystem, name: &str) -> Option<(u8, u8, u8)> {
    let literal = if let Some(status) = ds.status.roles.get(name) {
        ds.palette_value(&status.fg.dark).map(str::to_string)
    } else if let Some(tone) = ds.tones.get(name) {
        ds.palette_value(&tone.fg.dark).map(str::to_string)
    } else {
        ds.resolve(name, true).map(|r| r.literal)
    };
    literal
        .and_then(|l| colorgrad::Color::from_html(&l).ok())
        .map(|c| {
            let [r, g, b, _] = c.to_rgba8();
            (r, g, b)
        })
}

impl Theme {
    /// The theme of the compiled design at `depth`.
    pub fn new(depth: Depth) -> Theme {
        let ds = DesignSystem::compiled().ok();
        let pick = |name: &str, fallback: (u8, u8, u8)| {
            ds.and_then(|d| token(d, name)).unwrap_or(fallback)
        };
        // the fallbacks are what the declaration resolves to today; they matter only when the
        // compiled declaration cannot be read, which is a build defect reported elsewhere
        let mut rgb = vec![
            (Role::Ok, pick("ok", (110, 231, 183))),
            (Role::Warn, pick("warn", (253, 186, 116))),
            (Role::Bad, pick("bad", (253, 164, 175))),
            (Role::Info, pick("info", (96, 165, 250))),
            (Role::Fg, pick("fg", (255, 255, 255))),
            (Role::Muted, pick("muted", (156, 163, 175))),
            (Role::Line, pick("gray-600", (75, 85, 99))),
            (Role::Accent, pick("accent", (96, 165, 250))),
        ];
        for (i, t) in TONES.iter().enumerate() {
            rgb.push((Role::Tone(i), pick(t, (148, 163, 184))));
        }
        let get = |r: Role| {
            rgb.iter()
                .find(|(k, _)| *k == r)
                .map_or((0, 0, 0), |(_, c)| *c)
        };
        let grad = |stops: &[(u8, u8, u8)]| {
            let colours: Vec<colorgrad::Color> = stops
                .iter()
                .map(|(r, g, b)| colorgrad::Color::from_rgba8(*r, *g, *b, 255))
                .collect();
            GradientBuilder::new()
                .colors(&colours)
                .mode(BlendMode::Oklab)
                .build::<LinearGradient>()
                // only an HTML or CSS colour or a domain can be refused, and none is given
                .expect("a gradient of RGB colours with no domain always builds")
        };
        let heat = grad(&[get(Role::Ok), get(Role::Warn), get(Role::Bad)]);
        let cool = grad(&[get(Role::Tone(3)), get(Role::Tone(1)), get(Role::Tone(5))]);
        Theme {
            depth,
            rgb,
            heat,
            cool,
        }
    }

    /// The colour of `role` at this depth; `None` when the terminal shows no colour.
    pub fn colour(&self, role: Role) -> Option<Color> {
        let (r, g, b) = self
            .rgb
            .iter()
            .find(|(k, _)| *k == role)
            .map_or((255, 255, 255), |(_, c)| *c);
        match self.depth {
            Depth::None => None,
            Depth::Ansi16 => Some(named(role)),
            _ => Some(self.reduce(r, g, b)),
        }
    }

    /// An RGB colour reduced to this depth (the sixteen-colour depth keeps it as the 256-colour
    /// palette would, because a gradient has no meaning to name).
    fn reduce(&self, r: u8, g: u8, b: u8) -> Color {
        match self.depth {
            Depth::True => Color::Rgb(r, g, b),
            _ => {
                let q = |x: u8| (u16::from(x) * 5 + 127) / 255;
                Color::Indexed((16 + 36 * q(r) + 6 * q(g) + q(b)) as u8)
            }
        }
    }

    /// The style of text in `role`, bold when `bold`.
    pub fn style(&self, role: Role, bold: bool) -> Style {
        let mut s = Style::default();
        if let Some(c) = self.colour(role) {
            s = s.fg(c);
        }
        if bold {
            s = s.add_modifier(Modifier::BOLD);
        }
        s
    }

    /// The colour at `t` (0..1) of the heat gradient, healthy to critical; `None` without colour.
    pub fn heat(&self, t: f64) -> Option<Color> {
        self.along(&self.heat, t, Role::Warn)
    }

    /// The colour at `t` (0..1) of the cool gradient that charts are drawn in.
    pub fn cool(&self, t: f64) -> Option<Color> {
        self.along(&self.cool, t, Role::Tone(3))
    }

    fn along(&self, g: &LinearGradient, t: f64, named_as: Role) -> Option<Color> {
        match self.depth {
            Depth::None => None,
            Depth::Ansi16 => Some(named(named_as)),
            _ => {
                let [r, gg, b, _] = g.at(t.clamp(0.0, 1.0) as f32).to_rgba8();
                Some(self.reduce(r, gg, b))
            }
        }
    }

    /// The tone of a panel, by its index in the registry.
    pub fn tone(&self, i: usize) -> Role {
        Role::Tone(i % TONES.len())
    }
}

/// The named colour a meaning takes on a sixteen-colour terminal.
fn named(role: Role) -> Color {
    match role {
        Role::Ok => Color::Green,
        Role::Warn => Color::Yellow,
        Role::Bad => Color::LightRed,
        Role::Info | Role::Accent => Color::LightBlue,
        Role::Fg => Color::White,
        Role::Muted => Color::Gray,
        Role::Line => Color::DarkGray,
        Role::Tone(i) => [
            Color::LightBlue,
            Color::LightMagenta,
            Color::LightGreen,
            Color::LightCyan,
            Color::LightYellow,
            Color::LightRed,
        ][i % 6],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_depth_is_read_from_the_environment_for_a_transcript() {
        assert_eq!(Depth::from_env(Some("truecolor"), false), Depth::True);
        assert_eq!(Depth::from_env(Some("24bit"), false), Depth::True);
        assert_eq!(Depth::from_env(None, false), Depth::Ansi256);
        assert_eq!(Depth::from_env(Some("truecolor"), true), Depth::None);
        // detection never panics, whatever the test's standard output is
        let _ = Depth::detect();
        for (profile, no_color, depth) in [
            (TermProfile::TrueColor, false, Depth::True),
            (TermProfile::Ansi256, false, Depth::Ansi256),
            (TermProfile::Ansi16, false, Depth::Ansi16),
            (TermProfile::NoColor, true, Depth::None),
            (TermProfile::NoTty, true, Depth::None),
            (TermProfile::NoColor, false, Depth::Ansi256),
            (TermProfile::NoTty, false, Depth::Ansi256),
        ] {
            assert_eq!(Depth::of(profile, no_color), depth, "{profile:?}");
        }
    }

    #[test]
    fn every_depth_gives_its_own_kind_of_colour_and_none_gives_none() {
        let t = Theme::new(Depth::True);
        assert!(matches!(t.colour(Role::Ok), Some(Color::Rgb(..))));
        assert!(matches!(t.heat(0.5), Some(Color::Rgb(..))));
        assert!(matches!(t.cool(2.0), Some(Color::Rgb(..))));
        let t = Theme::new(Depth::Ansi256);
        assert!(matches!(t.colour(Role::Bad), Some(Color::Indexed(_))));
        assert!(matches!(t.heat(0.0), Some(Color::Indexed(_))));
        let t = Theme::new(Depth::Ansi16);
        assert_eq!(t.colour(Role::Ok), Some(Color::Green));
        assert_eq!(t.colour(Role::Warn), Some(Color::Yellow));
        assert_eq!(t.colour(Role::Bad), Some(Color::LightRed));
        assert_eq!(t.heat(1.0), Some(Color::Yellow));
        assert_eq!(t.cool(1.0), Some(Color::LightCyan));
        for (i, r) in [
            Role::Info,
            Role::Fg,
            Role::Muted,
            Role::Line,
            Role::Accent,
            Role::Tone(7),
        ]
        .into_iter()
        .enumerate()
        {
            assert!(t.colour(r).is_some(), "{i}");
        }
        let t = Theme::new(Depth::None);
        assert_eq!(t.colour(Role::Ok), None);
        assert_eq!(t.heat(0.3), None);
        assert_eq!(
            t.style(Role::Bad, true),
            Style::default().add_modifier(Modifier::BOLD)
        );
        assert_eq!(t.tone(8), Role::Tone(2));
    }

    #[test]
    fn the_status_colours_are_the_designs_and_the_gradient_runs_between_them() {
        let t = Theme::new(Depth::True);
        let ds = DesignSystem::compiled().expect("the compiled declaration reads");
        let (r, g, b) = token(ds, "ok").expect("ok resolves");
        assert_eq!(t.colour(Role::Ok), Some(Color::Rgb(r, g, b)));
        // the gradient's ends are the status colours, give or take Oklab's rounding
        let near = |a: Option<Color>, b: Option<Color>| match (a, b) {
            (Some(Color::Rgb(r1, g1, b1)), Some(Color::Rgb(r2, g2, b2))) => {
                r1.abs_diff(r2) <= 2 && g1.abs_diff(g2) <= 2 && b1.abs_diff(b2) <= 2
            }
            _ => false,
        };
        assert!(near(t.heat(0.0), t.colour(Role::Ok)));
        assert!(near(t.heat(1.0), t.colour(Role::Bad)));
        assert!(!near(None, t.colour(Role::Bad)));
        assert!(token(ds, "no-such-token").is_none());
        assert!(token(ds, "blue").is_some(), "a tone resolves");
        assert!(token(ds, "muted").is_some(), "a role resolves");
    }
}
