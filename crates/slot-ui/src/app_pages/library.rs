//! The library: each book a sheet of paper on a cloth desk, its cover or first page on it, and
//! each folder a manila file with papers in it; and the reader, a page of paper or a PDF's page
//! laid on the cloth.

use super::skin::{Material, DESK_FOOT, DESK_HEAD};
use super::{
    edge, edge_of, first_shown, mix, reader_lines, reader_page, rgb, rgba, thumb, Align, FileIcon,
    Glyph, LibraryPage, ReaderPage, Rect, Sheet, Tile, READER_FOOT, READER_HEAD, READER_LINE_H,
    READER_MARGIN, READER_PX,
};
use crate::{text, ButtonLegend};

const SHEET_W: u32 = 108;
const SHEET_H: u32 = 140;
/// The name under a sheet, and how far a picked one lifts off the desk.
const CAPTION: u32 = 28;
const LIFT: u32 = 6;

/// The sheets across and the rows of them on a screen `w` by `h`.
pub(super) fn grid(w: u32, h: u32) -> (usize, usize) {
    let cols = if w >= 600 { 5 } else { 4 };
    let area = h.saturating_sub(DESK_HEAD + DESK_FOOT);
    let rows = (area / (SHEET_H + CAPTION + 8)).max(1);
    (cols, rows as usize)
}

impl LibraryPage {
    pub(super) fn draw(&self, s: &mut Sheet) {
        let (w, h) = (s.w, s.h);
        s.material((0, 0, w, h), Material::Linen);
        let (cols, rows) = grid(w, h);
        let gap = (w - cols as u32 * SHEET_W) / (cols as u32 + 1);
        let pitch = (h - DESK_HEAD - DESK_FOOT) / rows as u32;
        let shown = cols * rows;
        let first = first_shown(self.tiles.len(), self.cursor, shown, cols);
        for (slot, (at, tile)) in self
            .tiles
            .iter()
            .enumerate()
            .skip(first)
            .take(shown)
            .enumerate()
        {
            let (col, row) = ((slot % cols) as u32, (slot / cols) as u32);
            let x = gap + col * (SHEET_W + gap);
            let y = DESK_HEAD + row * pitch + (pitch - SHEET_H - CAPTION) / 2 + LIFT / 2;
            let lit = at == self.cursor;
            let rect = (x, y - if lit { LIFT } else { 0 }, SHEET_W, SHEET_H);
            match tile.icon {
                FileIcon::Folder => folder(s, rect, tile, lit),
                _ => sheet(s, rect, tile, lit, self.accent),
            }
            let ink = if lit { rgb(0xffffff) } else { rgb(0xa8aeb6) };
            s.etched(
                (x - gap / 2 + 2, y + SHEET_H + 4, SHEET_W + gap - 4, 24),
                &tile.name,
                ink,
                16.0,
                Align::Centre,
                rgba(0x000000, 0xd0),
                -1,
            );
            if lit {
                let (ax, ay) = (x + SHEET_W / 2 - 12, y + SHEET_H + 29);
                let [r, g, b] = self.accent;
                s.round((ax, ay, 24, 3), 1, [r, g, b, 0xff]);
            }
        }
        if self.tiles.is_empty() {
            s.engraved(
                (0, h / 2 - 20, w, 30),
                "Nothing here yet",
                rgb(0x8a919b),
                rgba(0x000000, 0xd0),
                22.0,
            );
        }
        s.desk_header(&self.title, self.back.as_deref(), &self.meta);
        let (caption, sub) = match self.tiles.get(self.cursor) {
            Some(tile) if self.status.is_empty() => (tile.name.as_str(), tile.detail.as_str()),
            Some(tile) => (tile.name.as_str(), self.status.as_str()),
            None => (self.status.as_str(), ""),
        };
        s.desk_footer(caption, sub, &self.legends);
    }
}

/// A sheet of paper lying on the desk, its corners curling up off it: the book's cover or first
/// page printed on it, else its first lines set small, else its title; with a ribbon marking a
/// book being read.
fn sheet(s: &mut Sheet, (x, y, w, h): Rect, tile: &Tile, lit: bool, accent: [u8; 3]) {
    // The curl lifts each bottom corner, so the shadow is deepest there.
    let curl = w * 2 / 5;
    for cx in [x.saturating_sub(2), x + w + 2 - curl] {
        s.shadow((cx, y + h - 12, curl, 12), 6, 6, rgba(0x000000, 0x90));
    }
    match lit {
        true => s.shadow((x, y + 8, w, h), 2, 18, rgba(0x000000, 0xb0)),
        false => s.shadow((x + 1, y + 3, w, h - 3), 1, 6, rgba(0x000000, 0x90)),
    }
    s.material((x, y, w, h), Material::Paper);
    match tile.picture.as_deref().and_then(|p| thumb(p, w, h)) {
        Some(px) => s.image(&px, w, h, x, y),
        None if !tile.lines.is_empty() => first_page(s, (x, y, w, h), tile),
        None => title_page(s, (x, y, w, h), tile),
    }
    // The light falling across it, darker toward the curled corners.
    s.gradient(
        (x, y, w, h / 3),
        0,
        rgba(0xffffff, 0x28),
        rgba(0xffffff, 0x00),
    );
    s.gradient(
        (x, y + h - 14, w, 14),
        0,
        rgba(0x000000, 0x00),
        rgba(0x000000, 0x18),
    );
    s.stroke((x, y, w, h), 0, 1.0, rgba(0x000000, 0x30));
    if tile.read.is_some() {
        ribbon(s, x + w - 24, y, accent);
    }
}

/// A book's first lines set small on its page, its name over them.
fn first_page(s: &mut Sheet, (x, y, w, h): Rect, tile: &Tile) {
    let Some(font) = text::label_font() else {
        return;
    };
    let (m, px, line) = (10, 6.5, 8);
    let ink = rgb(0x4a443c);
    s.text(
        (x + m, y + 8, w - 2 * m, 14),
        &tile.name,
        rgb(0x2b2620),
        9.0,
        Align::Left,
    );
    s.fill((x + m, y + 23, w - 2 * m, 1), rgba(0x2b2620, 0x40));
    let mut ly = y + 27;
    let lines = text::wrap_as_written(font, &tile.lines.join("\n"), (w - 2 * m) as f32, px);
    for l in &lines {
        if ly + line > y + h - 8 {
            break;
        }
        s.text((x + m, ly, w - 2 * m + 4, line), l, ink, px, Align::Left);
        ly += line;
    }
}

/// A plain title page: the name set in the middle between two short rules, and its kind.
fn title_page(s: &mut Sheet, (x, y, w, h): Rect, tile: &Tile) {
    let ink = rgb(0x3a342c);
    s.fill(
        (x + w / 2 - 14, y + h / 3 - 10, 28, 1),
        rgba(0x3a342c, 0x80),
    );
    // Small enough that no word of the title is broken across lines.
    let room = (w - 24) as f32;
    let mut px = 15.0;
    if let Some(font) = text::label_font() {
        while px > 9.0
            && tile
                .name
                .split(' ')
                .any(|word| text::wrap_as_written(font, word, room, px).len() > 1)
        {
            px -= 0.5;
        }
    }
    s.wrapped_aligned(
        (x + 10, y + h / 3, w - 20, 60),
        &tile.name,
        ink,
        px,
        Align::Centre,
    );
    s.fill(
        (x + w / 2 - 14, y + h / 3 + 66, 28, 1),
        rgba(0x3a342c, 0x80),
    );
    let kind = tile.detail.split(' ').next().unwrap_or("");
    s.text(
        (x, y + h - 26, w, 16),
        kind,
        rgb(0x8a8070),
        11.0,
        Align::Centre,
    );
}

/// A ribbon bookmark hanging over the top of a sheet at `x`, its end cut in a V.
fn ribbon(s: &mut Sheet, x: u32, y: u32, accent: [u8; 3]) {
    let (rw, rh) = (12.0, 38.0);
    let (fx, fy) = (x as f32, y as f32 - 3.0);
    let (cx, bottom) = (fx + rw / 2.0, fy + rh);
    let slope = 7.0 / (rw / 2.0);
    let shape = move |dx: f32| {
        move |px: f32, py: f32| {
            let px = px - dx;
            let band = edge(px, py, (fx, fy, rw, rh), 0.0);
            let notch =
                (py - (bottom - 7.0 + (px - cx).abs() * slope)) / (1.0 + slope * slope).sqrt();
            band.max(notch)
        }
    };
    let rect = (x.saturating_sub(1), y.saturating_sub(4), 15, 44);
    s.shape(rect, shape(1.0), |_, _| rgba(0x000000, 0x50));
    let [r, g, b] = accent;
    let (light, dark) = ([r, g, b, 0xff], mix([r, g, b, 0xff], rgb(0x000000), 0.35));
    s.shape(rect, shape(0.0), |_, py| mix(light, dark, py as f32 / 44.0));
    s.fill((x + 1, y.saturating_sub(3), 1, 30), rgba(0xffffff, 0x50));
}

/// A folder as a manila file lying on the desk, papers showing out of it, and how much is in it
/// on its label.
fn folder(s: &mut Sheet, (x, y, w, h): Rect, tile: &Tile, lit: bool) {
    let (fw, fh) = (w + 12, 104);
    let (fx, fy) = (x - 6, y + h - fh);
    match lit {
        true => s.shadow((fx, fy + 8, fw, fh), 4, 18, rgba(0x000000, 0xb0)),
        false => s.shadow((fx + 1, fy + 3, fw, fh - 3), 4, 6, rgba(0x000000, 0x90)),
    }
    s.gradient((fx + 8, fy, 46, 20), 4, rgb(0xd9b46e), rgb(0xcfa75e));
    s.gradient((fx, fy + 12, fw, fh - 12), 4, rgb(0xd6b06a), rgb(0xbf9450));
    for (dx, dy, dw) in [(10, 8, 20), (6, 14, 12)] {
        let paper = (fx + dx, fy + dy, fw - dw, 44);
        s.shadow(paper, 0, 3, rgba(0x000000, 0x40));
        s.material(paper, Material::Paper);
        s.stroke(paper, 0, 1.0, rgba(0x000000, 0x20));
    }
    let front = (fx, fy + 30, fw, fh - 30);
    s.shadow(
        (front.0, front.1 - 2, front.2, 6),
        2,
        3,
        rgba(0x4a3010, 0x60),
    );
    s.gradient(front, 4, rgb(0xf0d597), rgb(0xd9b066));
    s.fill((fx + 4, front.1, fw - 8, 1), rgba(0xfff4d6, 0xd0));
    s.stroke(front, 4, 1.0, rgba(0x7a5218, 0x70));
    let label = (fx + 16, front.1 + 18, fw - 32, 22);
    s.fill(label, rgb(0xfbf8ef));
    s.stroke(label, 0, 1.0, rgba(0x000000, 0x30));
    s.text(label, &tile.detail, rgb(0x5a4a36), 13.0, Align::Centre);
}

impl ReaderPage {
    pub(super) fn draw(&self, s: &mut Sheet) {
        let (w, h) = (s.w, s.h);
        let pdf = self.picture.is_some();
        let (ink, shade, dy) = match pdf {
            true => (rgb(0xc8ccd4), rgba(0x000000, 0xc0), -1),
            false => (rgb(0x8a7d66), rgba(0xffffff, 0xc0), 1),
        };
        match pdf {
            true => s.material((0, 0, w, h), Material::Linen),
            false => {
                s.material((0, 0, w, h), Material::Paper);
                // The fold of the binding down the left, and the pages' edges down the right.
                s.shape((0, 0, 30, h), edge_of((0, 0, 30, h), 0), |x, _| {
                    rgba(0x000000, (0x40 - 2 * x.min(30)) as u8)
                });
                for i in 0..3 {
                    s.fill((w - 3 - 3 * i, 0, 1, h), rgba(0x000000, 0x16));
                }
            }
        }
        s.etched(
            (60, 0, w - 120, READER_HEAD),
            &self.title,
            ink,
            17.0,
            Align::Centre,
            shade,
            dy,
        );
        match (&self.error, &self.picture) {
            (Some(e), _) => {
                s.glyph(Glyph::Alert, w / 2, h / 2 - 24, 56.0, ink);
                s.wrapped_aligned((40, h / 2 + 14, w - 80, 60), e, ink, 19.0, Align::Centre);
            }
            (None, Some(path)) => {
                let (pw, ph) = reader_page(w, h);
                let shown = crate::art::decode_near(path, pw, ph)
                    .and_then(|(src, sw, sh)| crate::art::fit_rgba(&src, sw, sh, pw, ph));
                if let Some((px, fw, fh)) = shown {
                    let (x, y) = ((w - fw) / 2, READER_HEAD + (ph - fh) / 2);
                    s.shadow((x, y + 3, fw, fh), 0, 10, rgba(0x000000, 0xd0));
                    s.image(&px, fw, fh, x, y);
                }
            }
            (None, None) => {
                for (i, line) in self.lines.iter().take(reader_lines(h)).enumerate() {
                    let ly = READER_HEAD + i as u32 * READER_LINE_H;
                    s.text(
                        (READER_MARGIN, ly, w - 2 * READER_MARGIN + 8, READER_LINE_H),
                        line,
                        rgb(0x2b2620),
                        READER_PX,
                        Align::Left,
                    );
                }
            }
        }
        let fy = h - READER_FOOT;
        let done = (self.page + 1) as f32 / self.pages.max(1) as f32;
        let (tx, tw) = (READER_MARGIN, w - 2 * READER_MARGIN);
        s.fill(
            (tx, fy + 8, tw, 2),
            rgba(0x000000, if pdf { 0x60 } else { 0x18 }),
        );
        s.fill((tx, fy + 8, (tw as f32 * done).round() as u32, 2), ink);
        let place = format!("{} of {}", self.page + 1, self.pages.max(1));
        s.etched(
            (0, fy + 16, w, 36),
            &place,
            ink,
            16.0,
            Align::Centre,
            shade,
            dy,
        );
        let back: Vec<_> = self
            .legends
            .iter()
            .filter(|l| l.buttons.contains(&ButtonLegend::B))
            .cloned()
            .collect();
        let rest: Vec<_> = self
            .legends
            .iter()
            .filter(|l| !l.buttons.contains(&ButtonLegend::B))
            .cloned()
            .collect();
        s.hints(&back, 16, fy + 20, ink, shade);
        let rw = s.hints_width(&rest);
        s.hints(&rest, w - 16 - rw, fy + 20, ink, shade);
    }
}
