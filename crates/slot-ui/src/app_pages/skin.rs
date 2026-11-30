//! What the apps' screens share: the surfaces they are made of, what the buttons do, and the
//! title and captions that float over a desk of cloth.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use super::{rgb, rgba, Align, Rect, Sheet};
use crate::bitmaps::button_legend;
use crate::page::{shrink, Legend};
use crate::ButtonLegend;

/// What a screen is made of, drawn once for each size and kept.
#[derive(Copy, Clone, PartialEq, Eq, Hash, Debug)]
pub(super) enum Material {
    /// Dark woven cloth.
    Linen,
    /// A book's page.
    Paper,
}

impl Material {
    fn colour(self, x: u32, y: u32) -> [u8; 4] {
        match self {
            Material::Linen => {
                let n = 0.42 * wave(x as f32 / 2.4, y, 1)
                    + 0.42 * wave(y as f32 / 2.4, x, 2)
                    + 0.3 * noise(x, y, 3);
                shift(rgb(0x30333a), (n - 0.57) * 34.0)
            }
            Material::Paper => {
                let n = 0.7 * noise(x, y, 4) + 0.3 * wave(x as f32 / 30.0, y / 30, 5);
                shift(rgb(0xf4efe2), (n - 0.5) * 7.0)
            }
        }
    }

    /// The whole of it, `w` by `h`.
    fn sheet(self, w: u32, h: u32) -> Arc<Vec<u8>> {
        type Kept = Mutex<HashMap<(Material, u32, u32), Arc<Vec<u8>>>>;
        static KEPT: OnceLock<Kept> = OnceLock::new();
        let kept = KEPT.get_or_init(Mutex::default);
        if let Some(px) = kept
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&(self, w, h))
        {
            return px.clone();
        }
        let mut px = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let at = ((y * w + x) * 4) as usize;
                px[at..at + 4].copy_from_slice(&self.colour(x, y));
            }
        }
        let px = Arc::new(px);
        kept.lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert((self, w, h), px.clone());
        px
    }
}

/// A number from nothing to one that `x`, `y` and `seed` always give.
fn noise(x: u32, y: u32, seed: u32) -> f32 {
    let mut h =
        x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h & 0xffff) as f32 / 65535.0
}

/// [`noise`] along a line, smooth between whole steps of `t`.
fn wave(t: f32, row: u32, seed: u32) -> f32 {
    let i = t.max(0.0).floor();
    let f = t.max(0.0) - i;
    let f = f * f * (3.0 - 2.0 * f);
    let (a, b) = (noise(i as u32, row, seed), noise(i as u32 + 1, row, seed));
    a + (b - a) * f
}

/// `c` lightened by `by`, or darkened for less than nothing.
fn shift(c: [u8; 4], by: f32) -> [u8; 4] {
    [
        (c[0] as f32 + by).clamp(0.0, 255.0) as u8,
        (c[1] as f32 + by).clamp(0.0, 255.0) as u8,
        (c[2] as f32 + by).clamp(0.0, 255.0) as u8,
        c[3],
    ]
}

impl Sheet {
    /// `rect` of the screen made of `m`.
    pub(super) fn material(&mut self, rect: Rect, m: Material) {
        let src = m.sheet(self.w, self.h);
        self.copy_from(&src, rect);
    }
}

/// The room a desk's title floats in at the top of the screen, and its name and buttons at the
/// bottom.
pub(super) const DESK_HEAD: u32 = 60;
pub(super) const DESK_FOOT: u32 = 66;

pub(super) const DESK_INK: [u8; 4] = rgb(0xd8dce2);
pub(super) const DESK_DIM: [u8; 4] = rgb(0x8a919b);
pub(super) const DESK_SHADE: [u8; 4] = rgba(0x000000, 0xd0);
/// The blue what is picked on a desk glows and is ringed with.
const LIT: u32 = 0x3d9bff;
/// How tall a button's picture stands in the hints, the words beside it, and the room between.
const HINT_ICON: u32 = 28;
const HINT_PX: f32 = 17.0;
const HINT_GAP: u32 = 22;

impl Sheet {
    /// `legends` as their buttons and labels, small, from `x` along `y`, in `ink`; gives where
    /// they end.
    pub(super) fn hints(
        &mut self,
        legends: &[Legend],
        x: u32,
        y: u32,
        ink: [u8; 4],
        shade: [u8; 4],
    ) -> u32 {
        let (icon, px) = (HINT_ICON, HINT_PX);
        // A light shade sits under the words, a dark one over them.
        let dy = if shade[0] > 0x80 { 1 } else { -1 };
        let mut at = x;
        for legend in legends {
            for &b in &legend.buttons {
                let (src, iw) = legend_icon(b, icon);
                self.image(&src, iw, icon, at, y);
                at += iw + 2;
            }
            let w = self.text_width(&legend.label, px).ceil() as u32 + 4;
            self.etched(
                (at + 3, y, w, icon),
                &legend.label,
                ink,
                px,
                Align::Left,
                shade,
                dy,
            );
            at += w + HINT_GAP;
        }
        at.saturating_sub(HINT_GAP)
    }

    /// How wide [`Sheet::hints`] draws `legends`.
    pub(super) fn hints_width(&self, legends: &[Legend]) -> u32 {
        let mut w = 0;
        for legend in legends {
            for &b in &legend.buttons {
                w += legend_icon(b, HINT_ICON).1 + 2;
            }
            w += self.text_width(&legend.label, HINT_PX).ceil() as u32 + 4 + 3 + HINT_GAP;
        }
        w.saturating_sub(HINT_GAP)
    }

    /// A thin dark bar down the right of `rect` saying where in the list the view is.
    pub(super) fn scroll_thumb(
        &mut self,
        (x, y, _, h): Rect,
        first: usize,
        shown: usize,
        all: usize,
        ink: [u8; 4],
    ) {
        if all <= shown || h < 24 {
            return;
        }
        let thumb = (h as usize * shown / all).max(24) as u32;
        let at = ((h - thumb) as usize * first / (all - shown)) as u32;
        self.round((x, y + at, 5, thumb), 3, ink);
    }

    /// Words pressed into the surface, in the middle of `rect`.
    pub(super) fn engraved(&mut self, rect: Rect, s: &str, ink: [u8; 4], shade: [u8; 4], px: f32) {
        self.etched(rect, s, ink, px, Align::Centre, shade, 1);
    }

    /// Across the top of a desk: its title in spaced capitals, what B does on the left, and
    /// `meta` on the right, floating over it with no bar.
    pub(super) fn desk_header(&mut self, title: &str, back: Option<&str>, meta: &str) {
        let w = self.w;
        self.gradient(
            (0, 0, w, DESK_HEAD + 10),
            0,
            rgba(0x000000, 0x60),
            rgba(0x000000, 0x00),
        );
        let b = [Legend::new(ButtonLegend::B, back.unwrap_or("Eject"))];
        let end = self.hints(&b, 16, (DESK_HEAD - HINT_ICON) / 2, DESK_DIM, DESK_SHADE);
        let meta_w = (self.text_width(meta, 16.0).ceil() as u32 + 4).min(w / 3);
        let side = (end + 16).max(meta_w + 32);
        self.etched(
            (w - 16 - meta_w, 0, meta_w, DESK_HEAD),
            meta,
            DESK_DIM,
            16.0,
            Align::Right,
            DESK_SHADE,
            -1,
        );
        let tight = std::mem::replace(&mut self.tight, false);
        self.etched(
            (side, 0, w.saturating_sub(2 * side), DESK_HEAD),
            &title.to_uppercase(),
            DESK_INK,
            20.0,
            Align::Centre,
            DESK_SHADE,
            -1,
        );
        self.tight = tight;
    }

    /// Across the bottom of a desk: `caption` over `sub` on the left, and what the buttons but B
    /// do on the right.
    pub(super) fn desk_footer(&mut self, caption: &str, sub: &str, legends: &[Legend]) {
        let (w, h) = (self.w, self.h);
        let y = h - DESK_FOOT;
        self.gradient(
            (0, y - 10, w, DESK_FOOT + 10),
            0,
            rgba(0x000000, 0x00),
            rgba(0x000000, 0x70),
        );
        let rest: Vec<Legend> = legends
            .iter()
            .filter(|l| !l.buttons.contains(&ButtonLegend::B))
            .cloned()
            .collect();
        let rw = self.hints_width(&rest);
        self.hints(
            &rest,
            w - 16 - rw,
            y + (DESK_FOOT - HINT_ICON) / 2,
            DESK_INK,
            DESK_SHADE,
        );
        let room = w.saturating_sub(rw + 48);
        match sub.is_empty() {
            true => self.etched(
                (18, y, room, DESK_FOOT),
                caption,
                rgb(0xffffff),
                20.0,
                Align::Left,
                DESK_SHADE,
                -1,
            ),
            false => {
                self.etched(
                    (18, y + 6, room, 28),
                    caption,
                    rgb(0xffffff),
                    20.0,
                    Align::Left,
                    DESK_SHADE,
                    -1,
                );
                self.etched(
                    (18, y + 34, room, 22),
                    sub,
                    DESK_DIM,
                    16.0,
                    Align::Left,
                    DESK_SHADE,
                    -1,
                );
            }
        }
    }
}

impl Sheet {
    /// The blue glow under something picked on the desk, drawn before it.
    pub(super) fn glow(&mut self, (x, y, w, h): Rect) {
        self.shadow((x - 4, y - 4, w + 8, h + 8), 6, 12, rgba(LIT, 0xc0));
    }

    /// The blue ring round something picked on the desk, drawn after it.
    pub(super) fn ring(&mut self, (x, y, w, h): Rect) {
        self.stroke((x - 5, y - 5, w + 10, h + 10), 6, 3.0, rgb(LIT));
    }

    /// A dark plate lifted off the cloth under what is picked, glowing and ringed as the
    /// gallery's prints are.
    pub(super) fn plate(&mut self, rect: Rect) {
        let (x, y, w, _) = rect;
        self.glow(rect);
        self.gradient(rect, 4, rgb(0x363a42), rgb(0x24272d));
        self.fill((x + 4, y, w - 8, 1), rgba(0xffffff, 0x18));
        self.ring(rect);
    }

    /// A line of a list on the desk: a groove under it, or a [`Sheet::plate`] under the picked
    /// one. Gives the ink to write on it in.
    pub(super) fn desk_row(&mut self, (x, y, w, h): Rect, lit: bool) -> [u8; 4] {
        match lit {
            true => {
                self.plate((x + 2, y + 4, w - 4, h - 8));
                rgb(0xffffff)
            }
            false => {
                self.fill((x + 6, y + h - 1, w - 12, 1), rgba(0x000000, 0x60));
                self.fill((x + 6, y + h, w - 12, 1), rgba(0xffffff, 0x0c));
                DESK_INK
            }
        }
    }

    /// A smoked-glass card floating over the desk, for a menu or a question.
    pub(super) fn smoked(&mut self, rect: Rect) {
        let (x, y, w, h) = rect;
        self.shadow((x, y + 6, w, h), 10, 18, rgba(0x000000, 0xd0));
        self.gradient(rect, 10, rgba(0x3c4048, 0xf6), rgba(0x24272d, 0xf6));
        self.fill((x + 10, y + 1, w - 20, 1), rgba(0xffffff, 0x28));
        self.stroke(rect, 10, 1.0, rgba(0x000000, 0xa0));
    }

    /// Words in spaced capitals, as the desk's title is set.
    pub(super) fn spaced(&mut self, rect: Rect, s: &str, ink: [u8; 4], px: f32, align: Align) {
        let tight = std::mem::replace(&mut self.tight, false);
        self.etched(rect, &s.to_uppercase(), ink, px, align, DESK_SHADE, -1);
        self.tight = tight;
    }
}

/// A track's place: the time gone on the left, the time it runs on the right, and between them
/// a groove filled blue as far as `done` with a silver knob on it.
pub(super) fn scrubber(
    s: &mut Sheet,
    (x, y, w, h): Rect,
    done: f32,
    gone: &str,
    total: &str,
    ink: [u8; 4],
) {
    let tw = 68;
    s.text((x, y, tw - 6, h), gone, ink, 16.0, Align::Right);
    s.text(
        (x + w - tw + 6, y, tw - 6, h),
        total,
        ink,
        16.0,
        Align::Left,
    );
    let (gx, gw) = (x + tw, w - 2 * tw);
    let gy = y + h / 2 - 5;
    s.round((gx, gy + 1, gw, 10), 5, rgba(0xffffff, 0x50));
    s.gradient((gx, gy, gw, 10), 5, rgb(0x2a2a2a), rgb(0x8a8a8a));
    let fill = (gw as f32 * done.clamp(0.0, 1.0)).round() as u32;
    if fill > 0 {
        s.gradient((gx, gy, fill.max(10), 10), 5, rgb(0x76bdff), rgb(0x0b5fd6));
    }
    let kx = gx + fill.min(gw);
    s.shadow((kx - 11, gy - 5, 22, 22), 11, 3, rgba(0x000000, 0x80));
    s.round((kx - 11, gy - 6, 22, 22), 11, rgb(0x5a5a5a));
    s.gradient((kx - 10, gy - 5, 20, 20), 10, rgb(0xffffff), rgb(0xb4b4b4));
}

/// A button's picture `h` tall, kept: its pixels and its width.
pub(super) fn legend_icon(which: ButtonLegend, h: u32) -> (Arc<Vec<u8>>, u32) {
    type Kept = Mutex<HashMap<(usize, u32), (Arc<Vec<u8>>, u32)>>;
    static KEPT: OnceLock<Kept> = OnceLock::new();
    let kept = KEPT.get_or_init(Mutex::default);
    let key = (which as usize, h);
    if let Some(icon) = kept.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return icon.clone();
    }
    let (src, sw, sh) = button_legend(which);
    let (px, w) = shrink(src, sw, sh, h);
    let icon = (Arc::new(px), w);
    kept.lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, icon.clone());
    icon
}
