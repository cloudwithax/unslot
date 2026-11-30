//! The music player, on the same cloth desk as the gallery: the playing record's sleeve with
//! the disc slid half out of it, how far through it is and the buttons that run it, and the
//! songs down the right as lines on the desk.

use super::skin::DESK_SHADE;
use super::skin::{legend_icon, scrubber, Material, DESK_DIM, DESK_FOOT, DESK_HEAD, DESK_INK};
use super::{
    clock, cover, edge, first_shown, mix, rgb, rgba, Align, Glyph, MusicPage, Rect, Sheet,
};
use crate::page::Legend;
use crate::ButtonLegend;

const MARGIN: u32 = 28;
/// The left of the desk the record lies on, and the songs' lines.
const DECK_W: u32 = 296;
const ROW: u32 = 52;
const NUM_W: u32 = 52;
/// The least room the album is given beside a song's name before it is left out.
const ALBUM_MIN: u32 = 70;

impl MusicPage {
    pub(super) fn draw(&self, s: &mut Sheet) {
        let (w, h) = (s.w, s.h);
        s.material((0, 0, w, h), Material::Linen);
        self.deck(s);
        self.songs(s);
        let meta = match self.tracks.len() {
            0 => String::new(),
            1 => "1 song".into(),
            n => format!("{n} songs"),
        };
        s.desk_header("Music", None, &meta);
        let (caption, sub) = match self.tracks.get(self.cursor) {
            Some(t) if !self.status.is_empty() => (t.name.as_str(), self.status.as_str()),
            Some(t) => (t.name.as_str(), t.album.as_str()),
            None => ("", ""),
        };
        let rest: Vec<Legend> = self
            .legends
            .iter()
            .filter(|l| {
                !l.buttons.iter().any(|b| {
                    matches!(
                        b,
                        ButtonLegend::L1 | ButtonLegend::R1 | ButtonLegend::X | ButtonLegend::Y
                    )
                })
            })
            .cloned()
            .collect();
        s.desk_footer(caption, sub, &rest);
    }

    /// The record on the left: its sleeve, the disc out of it while it plays, what it is, how
    /// far through, and the buttons.
    fn deck(&self, s: &mut Sheet) {
        let body = s.h - DESK_HEAD - DESK_FOOT;
        // The sleeve, with the words, the scrubber and the buttons under it.
        let side = body.saturating_sub(172).clamp(140, 210);
        let top = DESK_HEAD + (body - side - 156) / 2;
        let x = MARGIN;
        if self.loaded {
            record(
                s,
                x + side * 3 / 10 + side / 2,
                top + side / 2,
                side * 47 / 100,
            );
        }
        sleeve(s, self, (x, top, side, side));
        let cx = x + (DECK_W - MARGIN) / 2;
        let tw = DECK_W - MARGIN;
        let ty = top + side + 12;
        let (title, artist) = match self.loaded {
            true => (self.title.as_str(), self.artist.as_str()),
            false => ("Not Playing", ""),
        };
        s.etched(
            (x, ty, tw, 28),
            title,
            DESK_INK,
            20.0,
            Align::Centre,
            DESK_SHADE,
            -1,
        );
        s.text((x, ty + 28, tw, 22), artist, DESK_DIM, 16.0, Align::Centre);
        let done = match self.total {
            Some(t) if t > 0 && self.loaded => self.secs as f32 / t as f32,
            _ => 0.0,
        };
        let left = match (self.loaded, self.total) {
            (false, _) => String::new(),
            (true, Some(t)) => format!("-{}", clock(t.saturating_sub(self.secs))),
            (true, None) => "--:--".into(),
        };
        let gone = match self.loaded {
            true => clock(self.secs),
            false => String::new(),
        };
        scrubber(
            s,
            (x - 12, ty + 56, tw + 24, 26),
            done,
            &gone,
            &left,
            DESK_DIM,
        );
        let go = match self.loaded && !self.paused {
            true => Glyph::Pause,
            false => Glyph::Play,
        };
        let by = ty + 90;
        let keys = [
            (ButtonLegend::L1, Some(Glyph::Previous)),
            (ButtonLegend::X, Some(go)),
            (ButtonLegend::R1, Some(Glyph::Next)),
            (ButtonLegend::Y, None),
        ];
        let step = 64;
        let first = cx - step * 3 / 2;
        for (i, (button, glyph)) in keys.into_iter().enumerate() {
            key(s, first + i as u32 * step, by, button, glyph);
        }
    }

    /// The songs down the right, the one picked lifted off the cloth, the one playing marked.
    fn songs(&self, s: &mut Sheet) {
        let w = s.w;
        let (x, right) = (DECK_W + 12, w - 20);
        s.spaced(
            (x + 10, DESK_HEAD, right - x - 20, 30),
            &self.heading,
            DESK_DIM,
            14.0,
            Align::Left,
        );
        let top = DESK_HEAD + 32;
        let shown = ((s.h - DESK_FOOT - 6 - top) / ROW).max(1) as usize;
        let first = first_shown(self.tracks.len(), self.cursor, shown, 1);
        for (slot, (at, track)) in self
            .tracks
            .iter()
            .enumerate()
            .skip(first)
            .take(shown)
            .enumerate()
        {
            let y = top + slot as u32 * ROW;
            let lit = at == self.cursor;
            let ink = s.desk_row((x, y, right - x, ROW), lit);
            let dim = if lit { rgb(0xb4bac2) } else { DESK_DIM };
            match self.now == Some(at) {
                true => s.glyph(
                    if self.paused {
                        Glyph::Pause
                    } else {
                        Glyph::Play
                    },
                    x + NUM_W / 2,
                    y + ROW / 2,
                    18.0,
                    rgb(0x5aaeff),
                ),
                false => s.text(
                    (x, y, NUM_W, ROW),
                    &(at + 1).to_string(),
                    dim,
                    16.0,
                    Align::Centre,
                ),
            }
            // The name takes what it needs; the album, the rest.
            let room = right - 12 - (x + NUM_W);
            let name_w = (s.text_width(&track.name, 19.0).ceil() as u32 + 4).min(room);
            s.etched(
                (x + NUM_W, y, name_w, ROW),
                &track.name,
                ink,
                19.0,
                Align::Left,
                DESK_SHADE,
                -1,
            );
            let album_w = room.saturating_sub(name_w + 16);
            if album_w >= ALBUM_MIN {
                s.text(
                    (right - 12 - album_w, y, album_w, ROW),
                    &track.album,
                    dim,
                    16.0,
                    Align::Right,
                );
            }
        }
        if self.tracks.is_empty() {
            s.engraved(
                (x, top + 60, right - x, 30),
                &self.status,
                DESK_DIM,
                DESK_SHADE,
                20.0,
            );
        }
        s.scroll_thumb(
            (w - 10, top, 5, shown as u32 * ROW),
            first,
            shown,
            self.tracks.len(),
            rgba(0xffffff, 0x50),
        );
    }
}

/// The record's sleeve `rect`: the cover printed on card, or a plain dark card with a record
/// pressed into it when there is none.
fn sleeve(s: &mut Sheet, page: &MusicPage, rect: Rect) {
    let (x, y, side, _) = rect;
    s.shadow((x, y + 6, side, side), 3, 16, rgba(0x000000, 0xc0));
    let art = page
        .cover
        .as_ref()
        .filter(|_| page.loaded)
        .and_then(|c| cover(c, side));
    match art {
        Some(px) => s.image(&px, side, side, x, y),
        None => {
            s.gradient(rect, 3, rgb(0x3a3e46), rgb(0x1e2126));
            s.glyph(
                Glyph::Album,
                x + side / 2,
                y + side / 2,
                side as f32 * 0.38,
                rgba(0xffffff, 0x30),
            );
        }
    }
    // The card's edge catching the light, and its worn opening.
    s.stroke(rect, 3, 1.0, rgba(0xffffff, 0x20));
    s.fill((x + side - 2, y + 4, 2, side - 8), rgba(0x000000, 0x50));
}

/// A black disc at `cx`, `cy`, `r` across: fine grooves catching the light at two corners,
/// and a coloured label round the hole.
fn record(s: &mut Sheet, cx: u32, cy: u32, r: u32) {
    s.shadow(
        (cx - r, cy - r + 4, 2 * r, 2 * r),
        r,
        12,
        rgba(0x000000, 0xb0),
    );
    let (fx, fy, fr) = (cx as f32, cy as f32, r as f32);
    let label = fr * 0.34;
    let (x0, y0) = (cx - r, cy - r);
    s.shape(
        (x0, y0, 2 * r, 2 * r),
        move |px, py| (px - fx).hypot(py - fy) - fr,
        move |dx, dy| {
            let (px, py) = ((x0 + dx) as f32 + 0.5 - fx, (y0 + dy) as f32 + 0.5 - fy);
            let d = px.hypot(py);
            if d < label {
                return match d < 3.5 {
                    true => rgb(0x15171a),
                    false => mix(rgb(0xd8573f), rgb(0xa83a28), (py / label + 1.0) / 2.0),
                };
            }
            let groove = ((d * 1.7).sin() * 0.5 + 0.5) * 6.0;
            let sheen = (2.0 * py.atan2(px)).cos().powi(8) * 46.0;
            let rim = if d > fr - 3.0 || d < label + 4.0 {
                0.0
            } else {
                1.0
            };
            let v = (16.0 + groove + sheen * rim) as u8;
            [v, v, v.saturating_add(2), 0xff]
        },
    );
}

/// The handheld's `button` with what it does on the record: `glyph`, or a square for stop.
fn key(s: &mut Sheet, cx: u32, cy: u32, button: ButtonLegend, glyph: Option<Glyph>) {
    match glyph {
        Some(g) => s.etched_glyph(g, cx, cy + 12, 26.0, DESK_INK, DESK_SHADE, -1),
        None => {
            let side = 17.0;
            let b = (
                cx as f32 - side / 2.0,
                (cy + 12) as f32 - side / 2.0,
                side,
                side,
            );
            let around = (cx - 14, cy - 2, 28, 30);
            s.shape(
                around,
                move |x, y| edge(x, y + 1.0, b, 1.5),
                |_, _| DESK_SHADE,
            );
            s.shape(around, move |x, y| edge(x, y, b, 1.5), |_, _| DESK_INK);
        }
    }
    let (icon, iw) = legend_icon(button, 24);
    s.image(&icon, iw, 24, cx - iw / 2, cy + 32);
}
