//! The file manager, on the same cloth desk as the gallery: the folder as a list of lines or a
//! grid of icons, what is picked lifted off the cloth and ringed in blue, and what can be done
//! with it on a card of smoked glass beside it.

use std::f32::consts::SQRT_2;

use super::skin::Material;
use super::skin::{DESK_DIM, DESK_FOOT, DESK_HEAD, DESK_INK, DESK_SHADE};
use super::{
    edge, first_shown, rgb, rgba, thumb, Align, Dialog, FileIcon, FilesPage, Glyph, Menu, Rect,
    Sheet,
};
use crate::page::Legend;
use crate::{text, ButtonLegend};

/// The room round the list, a line of it, and its last two columns.
const MARGIN: u32 = 20;
const PAD: u32 = 8;
const ROW: u32 = 54;
const DATE_W: u32 = 170;
const SIZE_W: u32 = 110;
/// A grid's icon with its name, and the room between them.
const TILE_W: u32 = 160;
const TILE_H: u32 = 140;
const GAP: u32 = 12;
const ROW_GAP: u32 = 10;

/// How many lines a screen `h` tall lists at once.
pub(super) fn rows(h: u32) -> usize {
    (h.saturating_sub(DESK_HEAD + DESK_FOOT + 2 * PAD) / ROW).max(1) as usize
}

/// How many icons go across and down a screen `w` by `h`.
pub(super) fn grid(w: u32, h: u32) -> (usize, usize) {
    let cols = (w.saturating_sub(2 * 16) + GAP) / (TILE_W + GAP);
    let rows = (h.saturating_sub(DESK_HEAD + DESK_FOOT + 2 * PAD) + ROW_GAP) / (TILE_H + ROW_GAP);
    (cols.max(1) as usize, rows.max(1) as usize)
}

impl FilesPage {
    pub(super) fn draw(&self, s: &mut Sheet) {
        let (w, h) = (s.w, s.h);
        s.material((0, 0, w, h), Material::Linen);
        let picked = match self.grid {
            true => self.icons(s),
            false => self.list(s),
        };
        if self.rows.is_empty() {
            s.engraved(
                (0, h / 2 - 30, w, 30),
                "This folder is empty",
                DESK_DIM,
                DESK_SHADE,
                22.0,
            );
        }
        let n = self.crumbs.len();
        let title = self.crumbs.last().map_or("", String::as_str);
        let back = n.checked_sub(2).map(|i| self.crumbs[i].as_str());
        let meta = match self.status.is_empty() {
            true => self.meta.clone(),
            false => format!("{} · {}", self.meta, self.status),
        };
        s.desk_header(title, back, &meta);
        let (caption, sub) = match self.rows.get(self.cursor) {
            Some(row) => {
                let about: Vec<&str> = [row.date.as_str(), row.size.as_str()]
                    .into_iter()
                    .filter(|t| !t.is_empty())
                    .collect();
                (row.name.as_str(), about.join(" · "))
            }
            None => ("", String::new()),
        };
        s.desk_footer(caption, &sub, &self.legends);
        if let Some(menu) = &self.menu {
            let at = picked.unwrap_or((w / 2 - MENU_W / 2, DESK_HEAD + 20, 0, 0));
            context_menu(s, menu, at);
        }
        if let Some(dialog) = &self.dialog {
            dialog_box(s, dialog);
        }
    }

    /// The folder as lines across the desk: its icon, name, when it changed and its size; gives
    /// where the picked one is.
    fn list(&self, s: &mut Sheet) -> Option<Rect> {
        let w = s.w;
        let (x, right) = (MARGIN, w - MARGIN);
        let (size_x, date_x) = (right - SIZE_W, right - SIZE_W - DATE_W);
        let top = DESK_HEAD + PAD;
        let shown = rows(s.h);
        let first = first_shown(self.rows.len(), self.cursor, shown, 1);
        let mut picked = None;
        for (slot, (at, row)) in self
            .rows
            .iter()
            .enumerate()
            .skip(first)
            .take(shown)
            .enumerate()
        {
            let ry = top + slot as u32 * ROW;
            let lit = at == self.cursor;
            let ink = s.desk_row((x, ry, right - x, ROW), lit);
            if lit {
                picked = Some((x + 60, ry, right - x - 60, ROW));
            }
            let a = if row.faded { 0.45 } else { 1.0 };
            let fade = |c: [u8; 4]| [c[0], c[1], c[2], (c[3] as f32 * a) as u8];
            file_icon(s, row.icon, (x + 12, ry + 9, 36), a);
            s.etched(
                (x + 60, ry, date_x - x - 70, ROW),
                &row.name,
                fade(ink),
                20.0,
                Align::Left,
                DESK_SHADE,
                -1,
            );
            let dim = fade(if lit { rgb(0xb4bac2) } else { DESK_DIM });
            s.text(
                (date_x, ry, DATE_W - 8, ROW),
                &row.date,
                dim,
                16.0,
                Align::Left,
            );
            s.text(
                (size_x, ry, SIZE_W - 12, ROW),
                &row.size,
                dim,
                16.0,
                Align::Right,
            );
        }
        s.scroll_thumb(
            (w - 10, top, 5, shown as u32 * ROW),
            first,
            shown,
            self.rows.len(),
            rgba(0xffffff, 0x50),
        );
        picked
    }

    /// The folder as a grid of icons with their names under them, pictures as small prints.
    fn icons(&self, s: &mut Sheet) -> Option<Rect> {
        let w = s.w;
        let (cols, rows) = grid(w, s.h);
        let shown = cols * rows;
        let first = first_shown(self.rows.len(), self.cursor, shown, cols);
        let used = cols as u32 * (TILE_W + GAP) - GAP;
        let left = (w - used) / 2;
        let top = DESK_HEAD + PAD;
        let mut picked = None;
        for (slot, (at, row)) in self
            .rows
            .iter()
            .enumerate()
            .skip(first)
            .take(shown)
            .enumerate()
        {
            let (col, line) = ((slot % cols) as u32, (slot / cols) as u32);
            let rect = (
                left + col * (TILE_W + GAP),
                top + line * (TILE_H + ROW_GAP),
                TILE_W,
                TILE_H,
            );
            let (x, y, _, _) = rect;
            let lit = at == self.cursor;
            if lit {
                s.plate(rect);
                picked = Some((x + TILE_W / 2, y + 8, TILE_W / 2, TILE_H - 16));
            }
            let a = if row.faded { 0.45 } else { 1.0 };
            let side = 80;
            let icon = (x + (TILE_W - side) / 2, y + 8, side);
            if !row
                .picture
                .as_deref()
                .is_some_and(|p| snapshot(s, p, icon, a))
            {
                file_icon(s, row.icon, icon, a);
            }
            let ink = if lit { rgb(0xffffff) } else { DESK_INK };
            name_under(s, (x + 4, y + 94, TILE_W - 8, 42), &row.name, ink, a);
        }
        s.scroll_thumb(
            (w - 10, top, 5, rows as u32 * (TILE_H + ROW_GAP)),
            first / cols,
            rows,
            self.rows.len().div_ceil(cols),
            rgba(0xffffff, 0x50),
        );
        picked
    }
}

/// A file's icon `side` square at `x`, `y`, `a` of it showing: a manila folder, or a sheet of
/// paper with its corner turned down and what kind of file it is marked on it.
fn file_icon(s: &mut Sheet, icon: FileIcon, (x, y, side): (u32, u32, u32), a: f32) {
    let k = |c: [u8; 4]| [c[0], c[1], c[2], (c[3] as f32 * a) as u8];
    let f = side as f32;
    let (fx, fy) = (x as f32, y as f32);
    let at = |dx: f32, dy: f32, dw: f32, dh: f32| -> Rect {
        (
            (fx + dx * f) as u32,
            (fy + dy * f) as u32,
            (dw * f).max(1.0) as u32,
            (dh * f).max(1.0) as u32,
        )
    };
    let r = (f * 0.06).max(1.0) as u32;
    if icon == FileIcon::Folder {
        s.gradient(
            at(0.04, 0.1, 0.4, 0.2),
            r,
            k(rgb(0xd9ab4c)),
            k(rgb(0xcf9d3c)),
        );
        s.gradient(
            at(0.04, 0.17, 0.92, 0.72),
            r,
            k(rgb(0xdcae52)),
            k(rgb(0xb8862e)),
        );
        s.fill(at(0.12, 0.22, 0.76, 0.4), k(rgb(0xfdfdfb)));
        s.fill(at(0.12, 0.22, 0.76, 0.03), k(rgb(0xe4e4e0)));
        let front = at(0.04, 0.36, 0.92, 0.55);
        s.shadow(
            (front.0, front.1.saturating_sub(1), front.2, front.3),
            r,
            2,
            k(rgba(0x6a4a10, 0x50)),
        );
        s.gradient(front, r, k(rgb(0xfbe6a3)), k(rgb(0xecbd55)));
        s.fill(
            (front.0 + r, front.1, front.2 - 2 * r, 1),
            k(rgba(0xffffff, 0xc0)),
        );
        s.stroke(front, r, 1.0, k(rgba(0x9a6a1a, 0x70)));
        return;
    }
    let (pw, ph) = (f * 0.74, f * 0.94);
    let (px, py) = (fx + (f - pw) / 2.0, fy + f * 0.03);
    let fold = pw * 0.3;
    let page = move |inset: f32| {
        let b = (px + inset, py + inset, pw - 2.0 * inset, ph - 2.0 * inset);
        move |x: f32, y: f32| {
            let cut = ((x - (px + pw - fold)) - (y - py) - inset * SQRT_2) / SQRT_2;
            edge(x, y, b, 1.0).max(cut)
        }
    };
    let bounds = (
        px as u32,
        py as u32,
        pw.ceil() as u32 + 2,
        ph.ceil() as u32 + 2,
    );
    let below = page(0.0);
    s.shape(
        (bounds.0, bounds.1, bounds.2, bounds.3 + 1),
        move |x, y| below(x, y - 1.0),
        |_, _| k(rgba(0x000000, 0x28)),
    );
    s.shape(bounds, page(0.0), |_, _| k(rgb(0x98a3b1)));
    let last = bounds.3.max(2) as f32;
    s.shape(bounds, page(1.0), |_, dy| {
        k(super::mix(rgb(0xffffff), rgb(0xe9edf2), dy as f32 / last))
    });
    let flap = move |x: f32, y: f32| {
        let cut = ((x - (px + pw - fold)) - (y - py)) / SQRT_2;
        (px + pw - fold - x).max(y - (py + fold)).max(cut)
    };
    s.shape(bounds, flap, |_, _| k(rgb(0x98a3b1)));
    let inner = move |x: f32, y: f32| flap(x, y) + 1.0;
    s.shape(bounds, inner, |dx, dy| {
        k(super::mix(
            rgb(0xf6f8fa),
            rgb(0xcdd4dd),
            (dx as f32 - dy as f32 + fold) / (2.0 * fold),
        ))
    });
    let tint = icon.tint();
    let ink = k([tint[0], tint[1], tint[2], 0xff]);
    if side >= 40 {
        // Lines of writing above the mark, as on a page.
        for i in 0..3 {
            let ly = py + f * (0.2 + 0.08 * i as f32);
            let lw = if i == 0 { pw * 0.38 } else { pw * 0.6 };
            s.fill(
                ((px + pw * 0.16) as u32, ly as u32, lw as u32, 1),
                k(rgb(0xc8d0da)),
            );
        }
    }
    let mark = if side >= 40 { 0.42 } else { 0.5 };
    s.glyph(
        icon.glyph(),
        (px + pw / 2.0) as u32,
        (py + ph * 0.64) as u32,
        f * mark,
        ink,
    );
}

/// A picture's own small print in place of its icon; false if it will not show.
fn snapshot(s: &mut Sheet, path: &std::path::Path, (x, y, side): (u32, u32, u32), a: f32) -> bool {
    let (tw, th) = (side + 10, side * 3 / 4 + 4);
    let Some(px) = thumb(path, tw - 6, th - 6) else {
        return false;
    };
    let (tx, ty) = (x - 5, y + (side - th) / 2 + 4);
    s.shadow(
        (tx, ty + 1, tw, th),
        1,
        3,
        rgba(0x000000, (0x50 as f32 * a) as u8),
    );
    s.fill((tx, ty, tw, th), rgb(0xb0b0b0));
    s.fill((tx + 1, ty + 1, tw - 2, th - 2), rgb(0xffffff));
    s.image(&px, tw - 6, th - 6, tx + 3, ty + 3);
    if a < 1.0 {
        s.fill((tx, ty, tw, th), rgba(0xffffff, ((1.0 - a) * 255.0) as u8));
    }
    true
}

/// A name in up to two lines, centred under its icon, cut short with dots past that.
fn name_under(s: &mut Sheet, (x, y, w, h): Rect, name: &str, ink: [u8; 4], a: f32) {
    let px = 16.0;
    let ink = [ink[0], ink[1], ink[2], (255.0 * a) as u8];
    let lines = match text::label_font() {
        Some(font) => text::wrap_as_written(font, name, w as f32 - 6.0, px),
        None => vec![name.to_string()],
    };
    let line_h = h / 2;
    let rest = lines.get(1..).map(|l| l.join(" ")).unwrap_or_default();
    let first = lines.first().map_or("", String::as_str);
    for (i, line) in [first, rest.as_str()].into_iter().enumerate() {
        let rect = (x, y + i as u32 * line_h, w, line_h);
        s.etched(rect, line, ink, px, Align::Centre, DESK_SHADE, -1);
    }
}

/// The glyph a menu's row is marked with, by what it does.
fn action_glyph(label: &str) -> Option<Glyph> {
    match label.split(' ').next()? {
        "Copy" => Some(Glyph::Copy),
        "Cut" => Some(Glyph::Cut),
        "Paste" => Some(Glyph::Paste),
        "Rename" => Some(Glyph::Rename),
        "Delete" => Some(Glyph::Delete),
        "New" => Some(Glyph::NewFolder),
        _ => None,
    }
}

const MENU_W: u32 = 300;
const MENU_ROW: u32 = 46;
const MENU_HEAD: u32 = 42;
const MENU_FOOT: u32 = 52;

/// What can be done, on smoked glass by `at`, the file picked: below it, or above it where it
/// would run off the bottom.
fn context_menu(s: &mut Sheet, menu: &Menu, (ax, ay, _, ah): Rect) {
    let (w, h) = (s.w, s.h);
    let danger = menu.rows.iter().position(|r| r.danger);
    let n = menu.rows.len() as u32;
    let seps = u32::from(danger.is_some_and(|d| d > 0));
    let mh = MENU_HEAD + n * MENU_ROW + seps * 9 + MENU_FOOT;
    let mx = ax.min(w - MENU_W - 12);
    let below = ay + ah + 4;
    let my = match below + mh <= h - DESK_FOOT {
        true => below,
        false => ay
            .saturating_sub(mh + 4)
            .max(DESK_HEAD)
            .min(h.saturating_sub(mh + 8)),
    };
    s.smoked((mx, my, MENU_W, mh));
    s.text(
        (mx + 16, my + 4, MENU_W - 32, MENU_HEAD - 4),
        &menu.title,
        DESK_DIM,
        16.0,
        Align::Left,
    );
    let mut y = my + MENU_HEAD;
    for (i, row) in menu.rows.iter().enumerate() {
        if Some(i) == danger && i > 0 {
            groove(s, mx, y + 4);
            y += 9;
        }
        let lit = i == menu.cursor;
        if lit {
            let (top, bottom) = match row.danger {
                true => (rgb(0xe8605a), rgb(0xb3322b)),
                false => (rgb(0x5aaeff), rgb(0x1f6fd6)),
            };
            s.gradient((mx + 6, y + 1, MENU_W - 12, MENU_ROW - 2), 5, top, bottom);
        }
        let ink = match (lit, row.danger) {
            (true, _) => rgb(0xffffff),
            (false, true) => rgb(0xff8a7e),
            (false, false) => DESK_INK,
        };
        if let Some(g) = action_glyph(&row.label) {
            s.glyph(g, mx + 30, y + MENU_ROW / 2, 22.0, ink);
        }
        s.etched(
            (mx + 56, y, MENU_W - 68, MENU_ROW),
            &row.label,
            ink,
            19.0,
            Align::Left,
            DESK_SHADE,
            -1,
        );
        y += MENU_ROW;
    }
    groove(s, mx, y + 4);
    let hints = [
        Legend::new(ButtonLegend::A, "Choose"),
        Legend::new(ButtonLegend::B, "Close"),
    ];
    let hw = s.hints_width(&hints);
    s.hints(&hints, mx + (MENU_W - hw) / 2, y + 14, DESK_INK, DESK_SHADE);
}

/// A line pressed across a menu.
fn groove(s: &mut Sheet, mx: u32, y: u32) {
    s.fill((mx + 12, y, MENU_W - 24, 1), rgba(0x000000, 0x90));
    s.fill((mx + 12, y + 1, MENU_W - 24, 1), rgba(0xffffff, 0x14));
}

/// A card of smoked glass in the middle, the desk dimmed under it, asking before something is
/// done or showing it being done, with what each button does under it.
fn dialog_box(s: &mut Sheet, dialog: &Dialog) {
    let (w, h) = (s.w, s.h);
    s.fill((0, 0, w, h), rgba(0x000000, 0x90));
    let dw = 520.min(w - 40);
    let bar = if dialog.progress.is_some() { 34 } else { 0 };
    let dh = 168 + bar + 56;
    let (x, y) = ((w - dw) / 2, (h - dh) / 2);
    s.smoked((x, y, dw, dh));
    let (glyph, tint) = match dialog.progress {
        Some(_) => (Glyph::Copy, rgb(0x5aaeff)),
        None => (Glyph::Alert, rgb(0xf0b232)),
    };
    s.glyph(glyph, x + dw / 2, y + 40, 40.0, tint);
    s.spaced(
        (x + 16, y + 68, dw - 32, 30),
        &dialog.title,
        DESK_INK,
        18.0,
        Align::Centre,
    );
    s.wrapped_aligned(
        (x + 28, y + 104, dw - 56, 56),
        &dialog.body,
        DESK_DIM,
        17.0,
        Align::Centre,
    );
    if let Some(done) = dialog.progress {
        let (gx, gy, gw) = (x + 40, y + 176, dw - 80);
        s.round((gx, gy + 1, gw, 8), 4, rgba(0xffffff, 0x30));
        s.gradient((gx, gy, gw, 8), 4, rgb(0x15171a), rgb(0x3a3e45));
        let fill = (gw as f32 * done.clamp(0.0, 1.0)).round() as u32;
        if fill > 0 {
            s.gradient((gx, gy, fill.max(8), 8), 4, rgb(0x76bdff), rgb(0x0b5fd6));
        }
    }
    let hw = s.hints_width(&dialog.legends);
    s.hints(
        &dialog.legends,
        x + (dw - hw) / 2,
        y + dh - 44,
        DESK_INK,
        DESK_SHADE,
    );
}
