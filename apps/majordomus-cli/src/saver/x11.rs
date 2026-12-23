//! A window another program owns, drawn on as a grid of glyphs: the saver as an XScreenSaver
//! display mode.
//!
//! XScreenSaver creates one black window per monitor, names it in `XSCREENSAVER_WINDOW` and
//! starts the mode, which draws on that window, maps none of its own, reads no input and dies
//! by SIGTERM when its turn is over. This module is the drawing half: the same [`Canvas`] the
//! terminal paints, in one of the X server's own fixed fonts, through a client written in Rust
//! alone, so the static builds keep working.
//!
//! A frame is drawn into a pixmap, only the cells that changed, and copied to the window at
//! once, so nothing half drawn is ever seen. The window may be resized or destroyed at any
//! time: a resize refits the grid, and a destroyed window ends the saver.

use std::collections::BTreeMap;

use x11rb::connection::Connection;
use x11rb::cookie::{Cookie, VoidCookie};
use x11rb::errors::{ConnectionError, ReplyError};
use x11rb::protocol::xproto::{
    ChangeGCAux, ChangeWindowAttributesAux, Char2b, ConnectionExt, CreateGCAux, EventMask, Font,
    Gcontext, Pixmap, Rectangle, VisualClass, Window,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::x11_utils::TryParse;

use super::canvas::{Canvas, Rgb};

/// The variable XScreenSaver names the window in.
pub(crate) const VARIABLE: &str = "XSCREENSAVER_WINDOW";

/// The server's fixed fonts, largest first: the first that leaves room for [`ROOM`] is taken,
/// so a preview the size of a stamp and a large monitor are both readable.
const FONTS: [&str; 5] = [
    "-misc-fixed-medium-r-normal--20-200-75-75-c-100-iso10646-1",
    "-misc-fixed-medium-r-normal--15-140-75-75-c-90-iso10646-1",
    "-misc-fixed-medium-r-normal--13-120-75-75-c-70-iso10646-1",
    "-misc-fixed-medium-r-normal--8-80-75-75-c-50-iso10646-1",
    "fixed",
];

/// The grid a font should leave: columns and rows.
const ROOM: (u16, u16) = (80, 24);

/// The most glyphs one drawing request carries; the protocol counts them in a byte.
const RUN: usize = 254;

const BLACK: Rgb = Rgb(0, 0, 0);

/// A window id as XScreenSaver writes it: `0x` and hexadecimal, or decimal.
pub(crate) fn window_id(text: &str) -> Result<u32, String> {
    let text = text.trim();
    let hex = text.strip_prefix("0x").or_else(|| text.strip_prefix("0X"));
    let id = match hex {
        Some(hex) => u32::from_str_radix(hex, 16),
        None => text.parse(),
    };
    match id {
        Ok(id) if id != 0 => Ok(id),
        _ => Err(format!("{text:?} is not a window id")),
    }
}

/// The server's value of one 8-bit channel under its mask.
fn channel(value: u8, mask: u32) -> u32 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let most = u64::from(mask >> shift);
    ((u64::from(value) * most / 255) as u32) << shift
}

fn glyph(ch: char) -> Char2b {
    let code = u16::try_from(u32::from(ch)).unwrap_or(u16::from(b'?'));
    let [byte1, byte2] = code.to_be_bytes();
    Char2b { byte1, byte2 }
}

/// Glyphs that follow one another in one row and one colour.
struct Run {
    x: usize,
    y: usize,
    text: Vec<Char2b>,
}

/// The cells of `canvas` that are not what `shown` holds, as runs by colour; `shown` is brought up
/// to date.
fn changes(canvas: &Canvas, size: (usize, usize), shown: &mut [(char, Rgb)]) -> Vec<(Rgb, Run)> {
    let mut runs: Vec<(Rgb, Run)> = Vec::new();
    for y in 0..size.1 {
        for x in 0..size.0 {
            let c = canvas.get(x, y);
            let want = if c.lit() {
                (c.ch, c.colour())
            } else {
                (' ', BLACK)
            };
            let Some(now) = shown.get_mut(y * size.0 + x).filter(|now| **now != want) else {
                continue;
            };
            *now = want;
            match runs.last_mut() {
                Some((hue, run))
                    if *hue == want.1
                        && run.y == y
                        && run.x + run.text.len() == x
                        && run.text.len() < RUN =>
                {
                    run.text.push(glyph(want.0));
                }
                _ => runs.push((
                    want.1,
                    Run {
                        x,
                        y,
                        text: vec![glyph(want.0)],
                    },
                )),
            }
        }
    }
    runs
}

/// A window, and what is drawn on it now.
pub(crate) struct Surface {
    conn: RustConnection,
    window: Window,
    depth: u8,
    masks: [u32; 3],
    pixels: (u16, u16),
    pixmap: Pixmap,
    gc: Gcontext,
    /// A cell's width and height, and the baseline under its top.
    cell: (u16, u16),
    ascent: i16,
    shown: Vec<(char, Rgb)>,
    gone: bool,
}

/// A request and its answer, as one step that fails or does not.
fn ask<R: TryParse>(
    sent: Result<Cookie<'_, RustConnection, R>, ConnectionError>,
) -> Result<R, ReplyError> {
    sent.map_err(ReplyError::from).and_then(Cookie::reply)
}

/// A request without an answer, and whether the server took it.
fn done(sent: Result<VoidCookie<'_, RustConnection>, ConnectionError>) -> Result<(), ReplyError> {
    sent.map_err(ReplyError::from).and_then(VoidCookie::check)
}

/// A request nobody waits for. One that cannot be sent says the server is gone, and so does the
/// round trip that ends every frame: it is noticed there, once.
fn send<T>(sent: Result<T, ConnectionError>) {
    drop(sent);
}

impl Surface {
    /// Take up drawing on a window, or on the root window when none is named.
    pub(crate) fn open(window: Option<u32>) -> Result<Self, String> {
        let (conn, screen) = x11rb::connect(None).map_err(|e| format!("no X server: {e}"))?;
        let window = window.unwrap_or(conn.setup().roots[screen].root);
        let events = EventMask::STRUCTURE_NOTIFY | EventMask::EXPOSURE;
        let heard = ChangeWindowAttributesAux::new().event_mask(events);
        let found = ask(conn.get_geometry(window))
            .and_then(|g| ask(conn.get_window_attributes(window)).map(|a| (g, a)))
            .and_then(|f| done(conn.change_window_attributes(window, &heard)).map(|()| f));
        let (geometry, attributes) = found.map_err(|e| format!("window 0x{window:x}: {e}"))?;
        let masks = conn
            .setup()
            .roots
            .iter()
            .flat_map(|s| &s.allowed_depths)
            .flat_map(|d| &d.visuals)
            .find(|v| v.visual_id == attributes.visual && v.class == VisualClass::TRUE_COLOR)
            .map(|v| [v.red_mask, v.green_mask, v.blue_mask])
            .ok_or_else(|| format!("window 0x{window:x} does not show true colour"))?;
        let mut surface = Surface {
            conn,
            window,
            depth: geometry.depth,
            masks,
            pixels: (0, 0),
            pixmap: 0,
            gc: 0,
            cell: (1, 1),
            ascent: 0,
            shown: Vec::new(),
            gone: false,
        };
        let fitted = surface.fit(geometry.width, geometry.height);
        fitted.map(|()| surface)
    }

    /// The grid: columns and rows.
    pub(crate) fn size(&self) -> (usize, usize) {
        (
            usize::from((self.pixels.0 / self.cell.0).max(1)),
            usize::from((self.pixels.1 / self.cell.1).max(1)),
        )
    }

    /// Whether the window was destroyed, or the server went away.
    pub(crate) fn gone(&self) -> bool {
        self.gone
    }

    /// An id for a thing to be made. A server that has none left refuses what is made with 0.
    fn id(&self) -> u32 {
        self.conn.generate_id().unwrap_or_default()
    }

    /// Choose the font for a size in pixels and make a black pixmap of it.
    fn fit(&mut self, width: u16, height: u16) -> Result<(), String> {
        let (width, height) = (width.max(1), height.max(1));
        let open = |name: &&str| {
            let font = self.id();
            let opened = done(self.conn.open_font(font, name.as_bytes()));
            let info = opened.and_then(|()| ask(self.conn.query_font(font)));
            info.ok().map(|i| {
                let wide = i.max_bounds.character_width.max(1).unsigned_abs();
                let high = (i.font_ascent + i.font_descent).max(1).unsigned_abs();
                (font, (wide, high), i.font_ascent)
            })
        };
        let fonts: Vec<(Font, (u16, u16), i16)> = FONTS.iter().filter_map(open).collect();
        let roomy =
            |f: &&(Font, (u16, u16), i16)| width / f.1 .0 >= ROOM.0 && height / f.1 .1 >= ROOM.1;
        let chosen = fonts.iter().find(roomy).or(fonts.last());
        let chosen = chosen.copied().ok_or("the X server has no fixed font");
        chosen.map_err(String::from).map(|(font, cell, ascent)| {
            if self.pixmap != 0 {
                send(self.conn.free_pixmap(self.pixmap));
                send(self.conn.free_gc(self.gc));
            }
            let whole = Rectangle {
                x: 0,
                y: 0,
                width,
                height,
            };
            (self.pixmap, self.gc) = (self.id(), self.id());
            send(
                self.conn
                    .create_pixmap(self.depth, self.pixmap, self.window, width, height),
            );
            let ink = CreateGCAux::new()
                .font(font)
                .foreground(0)
                .background(0)
                .graphics_exposures(0);
            send(self.conn.create_gc(self.gc, self.pixmap, &ink));
            send(
                self.conn
                    .poly_fill_rectangle(self.pixmap, self.gc, &[whole]),
            );
            // the context keeps the font it draws in; the names are no longer needed
            for (font, ..) in &fonts {
                send(self.conn.close_font(*font));
            }
            (self.pixels, self.cell, self.ascent) = ((width, height), cell, ascent);
            let (w, h) = self.size();
            self.shown = vec![(' ', BLACK); w * h];
        })
    }

    /// Take in what the server said since the last frame.
    pub(crate) fn poll(&mut self) {
        let mut size = self.pixels;
        let mut exposed = false;
        loop {
            match self.conn.poll_for_event() {
                Ok(None) => break,
                Ok(Some(Event::ConfigureNotify(e))) => size = (e.width, e.height),
                Ok(Some(Event::DestroyNotify(_))) => self.gone = true,
                Ok(Some(Event::Expose(_))) => exposed = true,
                // a request that met a window already destroyed is followed by its notice
                Ok(Some(_)) => {}
                Err(_) => {
                    self.gone = true;
                    break;
                }
            }
        }
        if size != self.pixels {
            self.gone |= self.fit(size.0, size.1).is_err();
        }
        if exposed {
            self.show();
        }
    }

    /// Copy the pixmap to the window, all of it at once.
    fn show(&self) {
        let (w, h) = self.pixels;
        let (from, to) = (self.pixmap, self.window);
        send(self.conn.copy_area(from, to, self.gc, 0, 0, 0, 0, w, h));
        send(self.conn.flush());
    }

    /// Draw the cells that changed, and show the frame.
    pub(crate) fn paint(&mut self, canvas: &Canvas) {
        let size = self.size();
        let mut by_colour: BTreeMap<(u8, u8, u8), Vec<Run>> = BTreeMap::new();
        for (hue, run) in changes(canvas, size, &mut self.shown) {
            let runs = by_colour.entry((hue.0, hue.1, hue.2)).or_default();
            runs.push(run);
        }
        for ((r, g, b), runs) in by_colour {
            let pixel =
                channel(r, self.masks[0]) | channel(g, self.masks[1]) | channel(b, self.masks[2]);
            let ink = ChangeGCAux::new().foreground(pixel);
            send(self.conn.change_gc(self.gc, &ink));
            for run in runs {
                let x = (run.x * usize::from(self.cell.0)) as i16;
                let y = (run.y * usize::from(self.cell.1)) as i16 + self.ascent;
                send(
                    self.conn
                        .image_text16(self.pixmap, self.gc, x, y, &run.text),
                );
            }
        }
        self.show();
        // one round trip a frame: a slow server is waited for, never flooded
        self.gone |= ask(self.conn.get_input_focus()).is_err();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_id_is_read_as_the_daemon_and_the_settings_write_it() {
        assert_eq!(window_id("0x200000"), Ok(0x200000));
        assert_eq!(window_id("0X3A\n"), Ok(58));
        assert_eq!(window_id("58"), Ok(58));
        for wrong in ["", "0", "0x", "0x0", "window", "-1", "0x1ffffffff"] {
            assert!(window_id(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn a_channel_fills_its_mask_and_no_other() {
        assert_eq!(channel(255, 0x00ff_0000), 0x00ff_0000);
        assert_eq!(channel(0x12, 0x0000_ff00), 0x0000_1200);
        // 16-bit colour: five and six bits a channel
        assert_eq!(channel(255, 0xf800), 0xf800);
        assert_eq!(channel(0, 0x07e0), 0);
        assert_eq!(channel(255, 0), 0);
    }

    #[test]
    fn only_changed_cells_are_drawn_and_one_colour_is_one_run() {
        let mut canvas = Canvas::new(6, 2);
        let mut shown = vec![(' ', BLACK); 12];
        canvas.text(1, 0, "abc", Rgb(200, 0, 0), 0.8);
        canvas.put(4, 0, 'd', Rgb(0, 200, 0), 0.8);
        let first = changes(&canvas, (6, 2), &mut shown);
        let at: Vec<_> = first
            .iter()
            .map(|(_, r)| (r.x, r.y, r.text.len()))
            .collect();
        assert_eq!(at, [(1, 0, 3), (4, 0, 1)]);
        assert!(changes(&canvas, (6, 2), &mut shown).is_empty());
        canvas.put(2, 0, ' ', BLACK, 0.0);
        let cleared = changes(&canvas, (6, 2), &mut shown);
        assert_eq!((cleared[0].0, cleared[0].1.x, cleared.len()), (BLACK, 2, 1));
    }

    #[test]
    fn a_long_run_is_split_where_the_protocol_must() {
        let mut canvas = Canvas::new(600, 1);
        canvas.text(0, 0, &"x".repeat(600), Rgb(9, 99, 9), 0.8);
        let mut shown = vec![(' ', BLACK); 600];
        let runs = changes(&canvas, (600, 1), &mut shown);
        let lengths: Vec<_> = runs.iter().map(|(_, r)| r.text.len()).collect();
        assert_eq!(lengths, [RUN, RUN, 600 - 2 * RUN]);
    }
}
