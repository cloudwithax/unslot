//! The gallery: prints laid out on a cloth desk, a picture on its own with its name and buttons
//! over it in bands of shadow, and a video's controls the same.

use super::skin::{scrubber, Material, DESK_FOOT, DESK_HEAD};
use super::{
    clock, first_shown, rgb, rgba, thumb, Align, FileIcon, GalleryPage, Glyph, Rect, Sheet, Tile,
    VideoOsd, ViewerPage,
};
use crate::page::Legend;
use crate::plate::UndoFace;
use crate::ButtonLegend;

/// The bands of shadow over a picture or a video, and its title in them.
const BAND: u32 = 72;

const MARGIN: u32 = 16;
const GAP: u32 = 12;
const ROW_GAP: u32 = 14;

/// A print's size and how many go across and down a screen `w` by `h`.
fn layout(w: u32, h: u32) -> (u32, u32, usize, usize) {
    let cols = if w >= 600 { 4 } else { 3 };
    let pw = (w - 2 * MARGIN - (cols - 1) * GAP) / cols;
    let ph = pw * 3 / 4;
    let area = h.saturating_sub(DESK_HEAD + DESK_FOOT + 2 * GAP);
    let rows = ((area + ROW_GAP) / (ph + ROW_GAP)).max(1);
    (pw, ph, cols as usize, rows as usize)
}

pub(super) fn grid(w: u32, h: u32) -> (usize, usize) {
    let (_, _, cols, rows) = layout(w, h);
    (cols, rows)
}

impl GalleryPage {
    pub(super) fn draw(&self, s: &mut Sheet) {
        let (w, h) = (s.w, s.h);
        s.material((0, 0, w, h), Material::Linen);
        if self.tiles.is_empty() {
            s.engraved(
                (0, h / 2 - 30, w, 30),
                "No pictures or videos yet",
                rgb(0x8a9099),
                rgba(0x000000, 0xc0),
                22.0,
            );
        }
        let (pw, ph, cols, rows) = layout(w, h);
        let shown = cols * rows;
        let first = first_shown(self.tiles.len(), self.cursor, shown, cols);
        let used = rows as u32 * (ph + ROW_GAP) - ROW_GAP;
        let top = DESK_HEAD + (h - DESK_HEAD - DESK_FOOT - used) / 2;
        let left = (w - (cols as u32 * (pw + GAP) - GAP)) / 2;
        for (slot, (at, tile)) in self
            .tiles
            .iter()
            .enumerate()
            .skip(first)
            .take(shown)
            .enumerate()
        {
            let (col, row) = ((slot % cols) as u32, (slot / cols) as u32);
            let rect = (left + col * (pw + GAP), top + row * (ph + ROW_GAP), pw, ph);
            print(s, rect, tile, at == self.cursor);
        }
        s.scroll_thumb(
            (w - 8, top, 5, used),
            first / cols,
            rows,
            self.tiles.len().div_ceil(cols),
            rgba(0xffffff, 0x50),
        );
        let (caption, sub) = match self.tiles.get(self.cursor) {
            Some(tile) => (tile.name.as_str(), self.status.as_str()),
            None => (self.status.as_str(), ""),
        };
        s.desk_header(&self.title, self.back.as_deref(), &self.meta);
        s.desk_footer(caption, sub, &self.legends);
    }
}

/// A tile as a print with a white border, a strip of film for a video, or a pile of prints for
/// an album; ringed blue when `lit`.
fn print(s: &mut Sheet, (x, y, w, h): Rect, tile: &Tile, lit: bool) {
    let video = tile.icon == FileIcon::Video;
    let album = tile.icon == FileIcon::Folder;
    if lit {
        s.glow((x, y, w, h));
    }
    if album {
        for (dx, dy, c) in [(8, 7, 0xc8c8c8), (4, 3, 0xe2e2e2)] {
            s.shadow((x + dx, y - dy + 2, w - 6, h), 2, 5, rgba(0x000000, 0x90));
            s.round((x + dx, y - dy, w - 6, h), 2, rgb(c));
        }
    }
    s.shadow((x, y + 3, w, h), 2, 7, rgba(0x000000, 0xb0));
    let inner = match video {
        true => {
            s.round((x, y, w, h), 2, rgb(0x161616));
            for side in [x + 3, x + w - 9] {
                let mut sy = y + 5;
                while sy + 5 < y + h - 3 {
                    s.round((side, sy, 6, 5), 1, rgba(0xffffff, 0xb0));
                    sy += 9;
                }
            }
            (x + 13, y + 3, w - 26, h - 6)
        }
        false => {
            s.round((x, y, w, h), 2, rgb(0xf8f8f6));
            (x + 5, y + 5, w - 10, h - 10)
        }
    };
    let (ix, iy, iw, ih) = inner;
    match tile.picture.as_deref().and_then(|p| thumb(p, iw, ih)) {
        Some(px) => s.image(&px, iw, ih, ix, iy),
        None => {
            s.gradient(inner, 0, rgb(0x4a4d54), rgb(0x24262b));
            // A video's play button stands in the middle instead.
            if !video {
                let glyph = match tile.icon {
                    FileIcon::Folder => Glyph::Pictures,
                    other => other.glyph(),
                };
                s.glyph(glyph, ix + iw / 2, iy + ih / 2, 44.0, rgb(0x7a7e86));
            }
        }
    }
    s.fill((ix, iy, iw, 1), rgba(0x000000, 0x30));
    if video {
        let (cx, cy) = (ix + iw / 2, iy + ih / 2);
        s.disc(cx, cy, 22, rgba(0x000000, 0x90));
        s.stroke((cx - 22, cy - 22, 44, 44), 22, 2.0, rgba(0xffffff, 0xe0));
        s.glyph(Glyph::Play, cx + 2, cy, 26.0, rgb(0xffffff));
    }
    if album {
        s.fill((ix, iy + ih - 28, iw, 28), rgba(0x000000, 0xa8));
        s.text(
            (ix + 4, iy + ih - 28, iw - 8, 28),
            &tile.name,
            rgb(0xffffff),
            16.0,
            Align::Centre,
        );
    }
    if lit {
        s.ring((x, y, w, h));
    }
}

impl ViewerPage {
    pub(super) fn draw(&self, s: &mut Sheet) {
        let (w, h) = (s.w, s.h);
        s.fill((0, 0, w, h), rgb(0x000000));
        let shown = match &self.error {
            Some(_) => None,
            None => crate::art::decode_near(&self.path, w, h)
                .and_then(|(src, sw, sh)| crate::art::fit_rgba(&src, sw, sh, w, h)),
        };
        match shown {
            Some((px, fw, fh)) => s.image(&px, fw, fh, (w - fw) / 2, (h - fh) / 2),
            None => {
                let why = self
                    .error
                    .as_deref()
                    .unwrap_or("This picture will not open");
                s.glyph(Glyph::Alert, w / 2, h / 2 - 24, 56.0, rgb(0x5a5e66));
                s.text(
                    (0, h / 2 + 14, w, 30),
                    why,
                    rgb(0x9a9ea6),
                    20.0,
                    Align::Centre,
                );
            }
        }
        if !self.chrome {
            return;
        }
        title_band(s, &self.name, &self.back, &self.place);
        let y = s.h - BAND;
        shade_band(s, y, false);
        let lw = s.hints_width(&self.legends);
        s.hints(
            &self.legends,
            (w - lw) / 2,
            y + 30,
            rgb(0xffffff),
            rgba(0x000000, 0xc0),
        );
    }
}

/// The video's picture, `w` by `h`, with its title, where it is and its buttons over it.
pub fn video_osd(frame: &[u8], w: u32, h: u32, osd: &VideoOsd) -> UndoFace {
    let mut s = Sheet {
        px: frame.to_vec(),
        w,
        h,
        tight: true,
    };
    let back = osd
        .legends
        .iter()
        .find(|l| l.buttons.contains(&ButtonLegend::B))
        .map_or("Done", |l| l.label.as_str());
    title_band(&mut s, &osd.title, back, "");
    let band = 104;
    let y = h - band;
    s.gradient(
        (0, y, w, band),
        0,
        rgba(0x000000, 0x00),
        rgba(0x000000, 0xc8),
    );
    let done = match osd.total {
        Some(t) if t > 0 => osd.secs as f32 / t as f32,
        _ => 0.0,
    };
    let total = osd.total.map(clock).unwrap_or_else(|| "--:--".into());
    scrubber(
        &mut s,
        (16, y + 16, w - 32, 28),
        done,
        &clock(osd.secs),
        &total,
        rgb(0xffffff),
    );
    let legends: Vec<_> = osd
        .legends
        .iter()
        .filter(|l| !l.buttons.contains(&ButtonLegend::B))
        .cloned()
        .collect();
    let lw = s.hints_width(&legends);
    s.hints(
        &legends,
        (w - lw) / 2,
        y + 60,
        rgb(0xffffff),
        rgba(0x000000, 0xc0),
    );
    if osd.paused {
        let (cx, cy) = (w / 2, h / 2);
        s.disc(cx, cy, 40, rgba(0x000000, 0x90));
        s.glyph(Glyph::Pause, cx, cy, 44.0, rgb(0xffffff));
    }
    s.face()
}

/// A band of shadow across the top or, `top` false, the bottom of a picture.
fn shade_band(s: &mut Sheet, y: u32, top: bool) {
    let (dark, clear) = (rgba(0x000000, 0xb8), rgba(0x000000, 0x00));
    let (a, b) = if top { (dark, clear) } else { (clear, dark) };
    let w = s.w;
    s.gradient((0, y, w, BAND), 0, a, b);
}

/// The title across the top of a picture or video in spaced capitals, what B does on the left,
/// and `place` on the right.
fn title_band(s: &mut Sheet, title: &str, back: &str, place: &str) {
    let w = s.w;
    shade_band(s, 0, true);
    let (ink, shade) = (rgb(0xffffff), rgba(0x000000, 0xc0));
    let b = [Legend::new(ButtonLegend::B, back)];
    let end = s.hints(&b, 16, 16, rgba(0xffffff, 0xd0), shade);
    let pw = s.text_width(place, 16.0).ceil() as u32 + 4;
    let side = (end + 16).max(pw + 32);
    s.etched(
        (w - 16 - pw, 0, pw, 60),
        place,
        rgba(0xffffff, 0xc0),
        16.0,
        Align::Right,
        shade,
        -1,
    );
    let tight = std::mem::replace(&mut s.tight, false);
    s.etched(
        (side, 0, w.saturating_sub(2 * side), 60),
        &title.to_uppercase(),
        ink,
        20.0,
        Align::Centre,
        shade,
        -1,
    );
    s.tight = tight;
}
