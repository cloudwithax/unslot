//! The letters a long press along the shelf opens: every initial on the shelf, set in thin type
//! on a frosted glass box, to jump straight to.

use crate::backdrop::ground_at;
use crate::draw::{Canvas, Draw, TexId};
use crate::hud::{Millis, PLATE_H};
use crate::plate::UndoFace;
use crate::slot_chrome::{ease, slot_name_y};
use crate::text;

/// How long Left or Right is held on the shelf before the letters open.
pub const LETTERS_HOLD_MS: Millis = 3_000;
/// How long the letters wait untouched before they put themselves away.
pub const LETTERS_IDLE_MS: Millis = 10_000;
pub const LETTERS_OPEN_MS: Millis = 280;
pub const LETTERS_CLOSE_MS: Millis = 240;
/// How long the lit pane takes to slide from one letter to the next.
pub const LETTERS_GLIDE_MS: Millis = 140;

/// The most letters to a row: 27 make three rows of nine.
const COLS: usize = 9;
pub const LETTER_CELL_W: u32 = 60;
pub const LETTER_CELL_H: u32 = 64;
const PAD_X: u32 = 26;
const PAD_Y: u32 = 22;
const PANEL_RADIUS: f32 = 26.0;
/// Room round the panel's picture for its shadow.
const PANEL_SHADOW: u32 = 30;
const PILL_W: u32 = 52;
const PILL_H: u32 = 58;
const PILL_RADIUS: f32 = 16.0;
const PILL_SHADOW: u32 = 10;

const DIM_PX: f32 = 36.0;
const LIT_PX: f32 = 50.0;
const DIM_ALPHA: f32 = 0.72;
/// The soft dark halo round each letter: how far it spreads, how strong a thin stroke's gets, and
/// how dark it is at most.
const HALO_RADIUS: usize = 3;
const HALO_GAIN: f32 = 3.0;
const HALO: f32 = 0.3;
/// How small the box starts as it fades in.
const OPEN_SCALE: f32 = 0.92;

/// The wallpaper behind the glass is blurred at a quarter of its size, which the GPU's filtering
/// smooths back up for nothing.
const FROST_STEP: u32 = 4;
const FROST_RADIUS: usize = 4;
const FROST_PASSES: usize = 3;
/// How far the blurred wallpaper is darkened under the glass, so white letters stay readable on
/// a bright one.
const FROST_SCRIM: f32 = 0.42;

const TINT: [u8; 3] = [0xec, 0xf1, 0xff];

/// A lit glass shape: its fill and rim alpha from top to bottom, and the shadow it casts.
struct Glass {
    radius: f32,
    fill: (f32, f32),
    sheen: f32,
    rim: (f32, f32),
    shadow: f32,
    blur: f32,
    drop: f32,
}

const PANEL: Glass = Glass {
    radius: PANEL_RADIUS,
    fill: (0.17, 0.08),
    sheen: 0.07,
    rim: (0.55, 0.14),
    shadow: 0.32,
    blur: 24.0,
    drop: 8.0,
};

const PILL: Glass = Glass {
    radius: PILL_RADIUS,
    fill: (0.26, 0.15),
    sheen: 0.08,
    rim: (0.75, 0.28),
    shadow: 0.22,
    blur: 8.0,
    drop: 3.0,
};

#[derive(Copy, Clone, PartialEq, Debug)]
struct Glide {
    from: (f32, f32),
    left: usize,
    started: Millis,
}

#[derive(Copy, Clone, PartialEq, Debug)]
struct Close {
    started: Millis,
    from: f32,
}

#[derive(Clone, PartialEq, Debug)]
pub struct LetterPicker {
    letters: Vec<char>,
    at: usize,
    opened: Millis,
    touched: Millis,
    glide: Option<Glide>,
    close: Option<Close>,
}

/// The initials of `names` as the shelf files them, each once: `#` for numbers, signs and
/// non-Latin titles, then A to Z in order.
pub fn shelf_letters<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<char> {
    let mut letters: Vec<char> = names.into_iter().map(slot_store::initial).collect();
    letters.sort_by_key(|c| (*c != '#', *c));
    letters.dedup();
    letters
}

/// How many letters go to a row and how many rows they make, the rows as even as they go.
pub fn letter_grid(n: usize) -> (usize, usize) {
    let rows = n.div_ceil(COLS).max(1);
    (n.div_ceil(rows).max(1), rows)
}

/// The glass box for `n` letters, its body without the shadow: centred across, and down in the
/// room between the top bar and the slot's name, where the carts were.
pub fn letter_panel(canvas: Canvas, n: usize) -> (f32, f32, f32, f32) {
    let (w, h) = panel_size(n);
    let (w, h) = (w as f32, h as f32);
    let middle = (PLATE_H + slot_name_y() + canvas.extra()) / 2.0;
    (canvas.centred(w).round(), (middle - h / 2.0).round(), w, h)
}

fn panel_size(n: usize) -> (u32, u32) {
    let (cols, rows) = letter_grid(n);
    (
        cols as u32 * LETTER_CELL_W + 2 * PAD_X,
        rows as u32 * LETTER_CELL_H + 2 * PAD_Y,
    )
}

impl LetterPicker {
    /// Opens on `letters` with `lit` lit, or the first when it is not one of them.
    pub fn open(letters: Vec<char>, lit: char, now: Millis) -> Self {
        let at = letters.iter().position(|c| *c == lit).unwrap_or(0);
        LetterPicker {
            letters,
            at,
            opened: now,
            touched: now,
            glide: None,
            close: None,
        }
    }

    pub fn letters(&self) -> &[char] {
        &self.letters
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn lit(&self) -> char {
        self.letters[self.at]
    }

    pub fn closing(&self) -> bool {
        self.close.is_some()
    }

    /// How far open the box is, 0 to 1, before easing.
    pub fn openness(&self, now: Millis) -> f32 {
        match self.close {
            Some(Close { started, from }) => {
                (from - now.saturating_sub(started) as f32 / LETTERS_CLOSE_MS as f32).max(0.0)
            }
            None => (now.saturating_sub(self.opened) as f32 / LETTERS_OPEN_MS as f32).min(1.0),
        }
    }

    pub fn finished(&self, now: Millis) -> bool {
        self.close.is_some() && self.openness(now) <= 0.0
    }

    /// Any press keeps the letters up a while longer.
    pub fn touch(&mut self, now: Millis) {
        self.touched = now;
    }

    /// Whether the letters have been left alone long enough to put themselves away.
    pub fn idle(&self, now: Millis) -> bool {
        self.close.is_none() && now.saturating_sub(self.touched) >= LETTERS_IDLE_MS
    }

    pub fn close(&mut self, now: Millis) {
        if self.close.is_none() {
            self.close = Some(Close {
                started: now,
                from: self.openness(now),
            });
        }
    }

    /// Along the letters, `by` at a time, round from the last to the first.
    pub fn step(&mut self, by: i32, now: Millis) {
        let n = self.letters.len() as i32;
        self.light((self.at as i32 + by).rem_euclid(n) as usize, now);
    }

    /// To the letter above or below, the nearest across; nothing past the top or bottom row.
    pub fn rows(&mut self, by: i32, now: Millis) {
        let (cols, rows) = letter_grid(self.letters.len());
        let row = self.at / cols;
        let to = row as i32 + by;
        if to < 0 || to >= rows as i32 {
            return;
        }
        let x = self.cell(self.at).0;
        let start = to as usize * cols;
        let end = (start + cols).min(self.letters.len());
        let nearest = (start..end).min_by(|a, b| {
            (self.cell(*a).0 - x)
                .abs()
                .total_cmp(&(self.cell(*b).0 - x).abs())
        });
        if let Some(i) = nearest {
            self.light(i, now);
        }
    }

    fn light(&mut self, i: usize, now: Millis) {
        if i == self.at {
            return;
        }
        self.glide = Some(Glide {
            from: self.pill(now),
            left: self.at,
            started: now,
        });
        self.at = i;
    }

    /// Where letter `i` sits, in cells from the box's inside corner: a short last row centred
    /// under the others.
    pub fn cell(&self, i: usize) -> (f32, f32) {
        let n = self.letters.len();
        let (cols, _) = letter_grid(n);
        let row = i / cols;
        let in_row = (n - row * cols).min(cols);
        let shift = (cols - in_row) as f32 / 2.0;
        ((i % cols) as f32 + shift, row as f32)
    }

    fn glided(&self, now: Millis) -> Option<(Glide, f32)> {
        let glide = self.glide?;
        let q = now.saturating_sub(glide.started) as f32 / LETTERS_GLIDE_MS as f32;
        (q < 1.0).then(|| (glide, ease(q)))
    }

    /// Where the lit pane is, in cells, on its way to the lit letter.
    pub fn pill(&self, now: Millis) -> (f32, f32) {
        let to = self.cell(self.at);
        match self.glided(now) {
            Some((glide, q)) => (
                glide.from.0 + (to.0 - glide.from.0) * q,
                glide.from.1 + (to.1 - glide.from.1) * q,
            ),
            None => to,
        }
    }

    /// How lit letter `i` is: the new one brightening as the last one dims.
    pub fn lit_level(&self, i: usize, now: Millis) -> f32 {
        match self.glided(now) {
            Some((_, q)) if i == self.at => q,
            Some((glide, q)) if i == glide.left => 1.0 - q,
            _ if i == self.at => 1.0,
            _ => 0.0,
        }
    }
}

/// The pictures the letters are drawn with, for the letters they were made for.
#[derive(Clone, PartialEq, Debug)]
pub struct LetterFaces {
    pub letters: Vec<char>,
    pub panel: (TexId, u32, u32),
    pub pill: (TexId, u32, u32),
    /// Each letter dim and lit, a cell in size.
    pub glyphs: Vec<[TexId; 2]>,
}

/// One letter in Open Sans Light, white, its ink centred across a cell and sat on the line every
/// letter shares: lit ones are bigger. A faint dark halo keeps the thin strokes clear of a bright
/// wallpaper showing through the glass.
pub fn letter_face(letter: char, lit: bool) -> UndoFace {
    let (w, h) = (LETTER_CELL_W, LETTER_CELL_H);
    let mut ink = vec![0u8; (w * h) as usize];
    if let Some(font) = text::light_font() {
        let px = if lit { LIT_PX } else { DIM_PX };
        let cap = font.metrics('H', px).height as f32;
        let (m, cov) = font.rasterize(letter, px);
        let x0 = ((w as f32 - m.width as f32) / 2.0).round() as i32;
        let baseline = ((h as f32 + cap) / 2.0).round();
        let y0 = (baseline - (m.height as f32 + m.ymin as f32)).round() as i32;
        for gy in 0..m.height {
            for gx in 0..m.width {
                let (x, y) = (x0 + gx as i32, y0 + gy as i32);
                if x < 0 || y < 0 || x >= w as i32 || y >= h as i32 {
                    continue;
                }
                ink[(y as u32 * w + x as u32) as usize] = cov[gy * m.width + gx];
            }
        }
    }
    let halo = spread(&ink, w as usize, h as usize);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for (i, (&g, &s)) in ink.iter().zip(&halo).enumerate() {
        let g = g as f32 / 255.0;
        let s = (s as f32 / 255.0 * HALO_GAIN).min(1.0) * HALO;
        let a = g + s * (1.0 - g);
        if a <= 0.0 {
            continue;
        }
        let v = (255.0 * g / a).round() as u8;
        rgba[i * 4..i * 4 + 4].copy_from_slice(&[v, v, v, (a * 255.0).round() as u8]);
    }
    UndoFace { rgba, w, h }
}

/// `ink` blurred by a running mean `HALO_RADIUS` either side, across and then down.
fn spread(ink: &[u8], w: usize, h: usize) -> Vec<u8> {
    let r = HALO_RADIUS as i32;
    let span = (2 * r + 1) as u32;
    let pass = |src: &[u8], along: usize, n: usize, stride: usize, step: usize| {
        let mut out = vec![0u8; src.len()];
        for line in 0..along {
            let at = |i: i32| -> u32 {
                if i < 0 || i >= n as i32 {
                    return 0;
                }
                src[line * stride + i as usize * step] as u32
            };
            let mut sum: u32 = (-r..=r).map(at).sum();
            for i in 0..n as i32 {
                out[line * stride + i as usize * step] = (sum / span) as u8;
                sum = sum + at(i + r + 1) - at(i - r);
            }
        }
        out
    };
    let across = pass(ink, h, w, w, 1);
    pass(&across, w, h, 1, w)
}

/// The frosted box for `n` letters, with its shadow round it.
pub fn letter_panel_face(n: usize) -> UndoFace {
    let (w, h) = panel_size(n);
    glass(w, h, PANEL_SHADOW, &PANEL)
}

/// The lit letter's own small pane of glass.
pub fn letter_pill_face() -> UndoFace {
    glass(PILL_W, PILL_H, PILL_SHADOW, &PILL)
}

/// `rgba`, `w` by `h`, shrunk to a quarter and blurred: what the glass shows through it.
pub fn frost(rgba: &[u8], w: u32, h: u32) -> UndoFace {
    let (fw, fh) = ((w / FROST_STEP).max(1), (h / FROST_STEP).max(1));
    let (fw_, fh_) = (fw as usize, fh as usize);
    let mut px = vec![[0u32; 3]; fw_ * fh_];
    let step = FROST_STEP as usize;
    for (y, row) in px.chunks_mut(fw_).enumerate() {
        for (x, out) in row.iter_mut().enumerate() {
            for sy in 0..step {
                let line = (y * step + sy).min(h as usize - 1) * w as usize;
                for sx in 0..step {
                    let at = (line + (x * step + sx).min(w as usize - 1)) * 4;
                    let Some(p) = rgba.get(at..at + 3) else {
                        continue;
                    };
                    for c in 0..3 {
                        out[c] += p[c] as u32;
                    }
                }
            }
            for c in out.iter_mut() {
                *c /= (step * step) as u32;
            }
        }
    }
    let mut scratch = vec![[0u32; 3]; fw_.max(fh_)];
    for _ in 0..FROST_PASSES {
        for y in 0..fh_ {
            box_blur(&mut px, y * fw_, 1, fw_, &mut scratch);
        }
        for x in 0..fw_ {
            box_blur(&mut px, x, fw_, fh_, &mut scratch);
        }
    }
    let rgba = px
        .iter()
        .flat_map(|p| [p[0] as u8, p[1] as u8, p[2] as u8, 0xff])
        .collect();
    UndoFace { rgba, w: fw, h: fh }
}

/// A running mean `FROST_RADIUS` either side along one row or column, the ends held.
fn box_blur(px: &mut [[u32; 3]], start: usize, stride: usize, n: usize, line: &mut [[u32; 3]]) {
    let r = FROST_RADIUS as i32;
    let at = |i: i32| px[start + i.clamp(0, n as i32 - 1) as usize * stride];
    let mut sum = [0u32; 3];
    for i in -r..=r {
        let p = at(i);
        for c in 0..3 {
            sum[c] += p[c];
        }
    }
    let span = (2 * r + 1) as u32;
    for (i, out) in line.iter_mut().take(n).enumerate() {
        *out = sum.map(|s| s / span);
        let (gone, come) = (at(i as i32 - r), at(i as i32 + r + 1));
        for c in 0..3 {
            sum[c] = sum[c] + come[c] - gone[c];
        }
    }
    for (i, p) in line.iter().take(n).enumerate() {
        px[start + i * stride] = *p;
    }
}

/// How far into a `w` by `h` box with corners of `r` the point is: below 0 inside, above outside.
fn rounded_distance(x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let qx = (x - w / 2.0).abs() - (w / 2.0 - r);
    let qy = (y - h / 2.0).abs() - (h / 2.0 - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn smooth(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A pane of tinted glass `w` by `h`, lit from above: brighter at the top of its fill and its
/// rim, with a soft shadow below it in the `pad` round it.
fn glass(w: u32, h: u32, pad: u32, g: &Glass) -> UndoFace {
    let (fw, fh) = (w + 2 * pad, h + 2 * pad);
    let (bw, bh) = (w as f32, h as f32);
    let mut rgba = vec![0u8; (fw * fh * 4) as usize];
    for py in 0..fh {
        let y = py as f32 + 0.5 - pad as f32;
        let t = (y / bh).clamp(0.0, 1.0);
        let fill = g.fill.0 + (g.fill.1 - g.fill.0) * t + g.sheen * smooth(0.5, 0.0, t);
        let rim = g.rim.0 + (g.rim.1 - g.rim.0) * t;
        for px in 0..fw {
            let x = px as f32 + 0.5 - pad as f32;
            let d = rounded_distance(x, y, bw, bh, g.radius);
            let inside = (0.5 - d).clamp(0.0, 1.0);
            // A rim a pixel and a half wide, just inside the edge.
            let edge = inside * (d + 2.0).clamp(0.0, 1.0);
            let lit = (inside * fill + edge * rim).min(1.0);
            let cast = rounded_distance(x, y - g.drop, bw, bh, g.radius);
            let shade = g.shadow * (1.0 - smooth(-g.blur * 0.4, g.blur, cast)) * (1.0 - inside);
            let a = lit + shade * (1.0 - lit);
            if a <= 0.0 {
                continue;
            }
            let k = lit / a;
            let at = ((py * fw + px) * 4) as usize;
            rgba[at] = (TINT[0] as f32 * k).round() as u8;
            rgba[at + 1] = (TINT[1] as f32 * k).round() as u8;
            rgba[at + 2] = (TINT[2] as f32 * k).round() as u8;
            rgba[at + 3] = (a * 255.0).round() as u8;
        }
    }
    UndoFace { rgba, w: fw, h: fh }
}

/// The blurred wallpaper the glass stands on, darkened, `level` of the way in.
pub fn draw_frost(canvas: Canvas, frost: Option<TexId>, level: f32, out: &mut Vec<Draw>) {
    if level <= 0.0 {
        return;
    }
    if let Some(tex) = frost {
        out.push(ground_at(canvas, tex, level));
    }
    out.push(Draw::Rect {
        x: 0.0,
        y: 0.0,
        w: canvas.w,
        h: canvas.h,
        colour: [0.0, 0.0, 0.0, FROST_SCRIM * level],
    });
}

/// The glass box and its letters, growing into place as they fade in.
pub fn draw_letter_picker(
    canvas: Canvas,
    picker: &LetterPicker,
    faces: &LetterFaces,
    now: Millis,
    out: &mut Vec<Draw>,
) {
    let level = ease(picker.openness(now));
    if level <= 0.0 || faces.letters != picker.letters() {
        return;
    }
    let n = picker.letters().len();
    let (bx, by, bw, bh) = letter_panel(canvas, n);
    let scale = OPEN_SCALE + (1.0 - OPEN_SCALE) * level;
    let (cx, cy) = (bx + bw / 2.0, by + bh / 2.0);
    let place = |x: f32, y: f32, w: f32, h: f32| {
        let (x, y) = (cx + (x - cx) * scale, cy + (y - cy) * scale);
        match scale < 1.0 {
            true => (x, y, w * scale, h * scale),
            false => (x.round(), y.round(), w, h),
        }
    };
    let tex = |(x, y, w, h): (f32, f32, f32, f32), tex: TexId, alpha: f32| Draw::Tex {
        x,
        y,
        w,
        h,
        tex,
        alpha,
    };
    let (panel, pw, ph) = faces.panel;
    out.push(tex(
        place(
            cx - pw as f32 / 2.0,
            cy - ph as f32 / 2.0,
            pw as f32,
            ph as f32,
        ),
        panel,
        level,
    ));
    let (cell_w, cell_h) = (LETTER_CELL_W as f32, LETTER_CELL_H as f32);
    let origin = |(col, row): (f32, f32)| {
        (
            bx + PAD_X as f32 + col * cell_w,
            by + PAD_Y as f32 + row * cell_h,
        )
    };
    let (pill, lw, lh) = faces.pill;
    let (px, py) = origin(picker.pill(now));
    out.push(tex(
        place(
            px + (cell_w - lw as f32) / 2.0,
            py + (cell_h - lh as f32) / 2.0,
            lw as f32,
            lh as f32,
        ),
        pill,
        level,
    ));
    for (i, [dim, lit]) in faces.glyphs.iter().copied().enumerate() {
        let (x, y) = origin(picker.cell(i));
        let at = place(x, y, cell_w, cell_h);
        let shine = picker.lit_level(i, now);
        if shine < 1.0 {
            out.push(tex(at, dim, level * DIM_ALPHA * (1.0 - shine)));
        }
        if shine > 0.0 {
            out.push(tex(at, lit, level * shine));
        }
    }
}
