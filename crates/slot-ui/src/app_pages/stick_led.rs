//! Visual Stick LED Color Picker (Hue / Saturation / Brightness sliders with live glowing
//! thumbstick ring preview) and Custom Cycle Sequence Editor (add, edit, reorder, and remove
//! color stops) on the same tactile linen desk as the other built-in pages.

use super::skin::{Material, DESK_DIM, DESK_FOOT, DESK_HEAD, DESK_INK, DESK_SHADE};
use super::{first_shown, mix, rgb, rgba, Align, Rect, Sheet, StickLedPage, StickLedScreen};

const MARGIN: u32 = 28;
const PREVIEW_W: u32 = 264;
const ROW: u32 = 54;

impl StickLedPage {
    pub(super) fn draw(&self, s: &mut Sheet) {
        let (w, h) = (s.w, s.h);
        s.material((0, 0, w, h), Material::Linen);

        let (title, back, meta, preview_rgb, caption, sub) = match &self.screen {
            StickLedScreen::Picker {
                heading,
                hue,
                sat,
                val,
                cursor,
            } => {
                let col = hsv_u8(*hue, *sat, *val);
                let hex = format!("#{:02X}{:02X}{:02X}", col[0], col[1], col[2]);
                let sub = format!("R {}  G {}  B {}", col[0], col[1], col[2]);
                let row_name = match cursor {
                    0 => "Hue",
                    1 => "Saturation",
                    _ => "Brightness",
                };
                self.draw_preview(s, col, &hex, &sub);
                self.draw_picker(s, *hue, *sat, *val, *cursor);
                (
                    heading.as_str(),
                    self.back.as_deref(),
                    hex,
                    col,
                    row_name.to_string(),
                    "Left/Right adjust · L1/R1 fast".to_string(),
                )
            }
            StickLedScreen::Sequence { stops, cursor } => {
                let active_rgb = stops
                    .get(*cursor)
                    .copied()
                    .or_else(|| stops.first().copied())
                    .unwrap_or([0x00, 0xe5, 0xff]);
                let hex = format!(
                    "#{:02X}{:02X}{:02X}",
                    active_rgb[0], active_rgb[1], active_rgb[2]
                );
                let sub = format!("{} stops · 3.5s smooth crossfade", stops.len());
                self.draw_preview(s, active_rgb, &hex, &sub);
                self.draw_sequence(s, stops, *cursor);
                let cap = if *cursor < stops.len() {
                    format!("Stop {}", cursor + 1)
                } else {
                    "Add color".into()
                };
                let hint = if *cursor < stops.len() {
                    "A edit · L1/R1 move · X remove".into()
                } else {
                    "A add new color stop".into()
                };
                (
                    "Stick LED Sequence",
                    self.back.as_deref(),
                    format!("{} / 8", stops.len()),
                    active_rgb,
                    cap,
                    hint,
                )
            }
        };
        let _ = preview_rgb;
        s.desk_header(title, back, &meta);
        s.desk_footer(&caption, &sub, &self.legends);
    }

    fn draw_preview(&self, s: &mut Sheet, color: [u8; 3], hex: &str, detail: &str) {
        let body = s.h - DESK_HEAD - DESK_FOOT;
        let cx = MARGIN + (PREVIEW_W - MARGIN) / 2;
        let cy = DESK_HEAD + body / 2 - 22;
        let r = (body / 2).clamp(64, 92);
        stick_ring(s, cx, cy, r, color);

        let tw = PREVIEW_W - MARGIN;
        let ty = cy + r + 16;
        s.etched(
            (MARGIN, ty, tw, 28),
            hex,
            DESK_INK,
            22.0,
            Align::Centre,
            DESK_SHADE,
            -1,
        );
        s.text(
            (MARGIN, ty + 28, tw, 22),
            detail,
            DESK_DIM,
            15.0,
            Align::Centre,
        );
    }

    fn draw_picker(&self, s: &mut Sheet, hue: u16, sat: u8, val: u8, cursor: usize) {
        let (x, right) = (PREVIEW_W + 18, s.w - 24);
        let w = right.saturating_sub(x);
        let top = DESK_HEAD + 24;
        let pitch = 84u32;

        let rows: [(&str, String, f32, usize); 3] = [
            ("Hue", format!("{hue}°"), f32::from(hue) / 360.0, 0),
            ("Saturation", format!("{sat}%"), f32::from(sat) / 100.0, 1),
            ("Brightness", format!("{val}%"), f32::from(val) / 100.0, 2),
        ];

        for (label, readout, frac, idx) in rows {
            let y = top + idx as u32 * pitch;
            let lit = idx == cursor;
            let ink = s.desk_row((x, y, w, 72), lit);
            let dim = if lit { rgb(0xd0d6de) } else { DESK_DIM };

            s.etched(
                (x + 14, y + 6, w / 2, 26),
                label,
                ink,
                18.0,
                Align::Left,
                DESK_SHADE,
                -1,
            );
            s.text(
                (right - 14 - 80, y + 6, 80, 26),
                &readout,
                dim,
                16.0,
                Align::Right,
            );

            let bar: Rect = (x + 14, y + 40, w.saturating_sub(28), 18);
            match idx {
                0 => rainbow_bar(s, bar),
                1 => {
                    let lo = hsv_u8(hue, 0, val);
                    let hi = hsv_u8(hue, 100, val);
                    horiz_gradient_bar(
                        s,
                        bar,
                        [lo[0], lo[1], lo[2], 0xff],
                        [hi[0], hi[1], hi[2], 0xff],
                    );
                }
                _ => {
                    let hi = hsv_u8(hue, sat, 100);
                    horiz_gradient_bar(s, bar, rgb(0x101216), [hi[0], hi[1], hi[2], 0xff]);
                }
            }
            s.stroke(bar, 9, 1.0, rgba(0xffffff, if lit { 0x60 } else { 0x26 }));

            // Slider thumb
            let thumb_x =
                bar.0 + ((bar.2.saturating_sub(14)) as f32 * frac.clamp(0.0, 1.0)).round() as u32;
            let thumb = (thumb_x, bar.1.saturating_sub(3), 14, 24);
            s.round(thumb, 7, if lit { rgb(0xffffff) } else { rgb(0xd0d6de) });
            s.stroke(thumb, 7, 1.5, rgba(0x000000, 0x90));
        }
    }

    fn draw_sequence(&self, s: &mut Sheet, stops: &[[u8; 3]], cursor: usize) {
        let (x, right) = (PREVIEW_W + 18, s.w - 24);
        let w = right.saturating_sub(x);
        let can_add = stops.len() < 8;
        let total_rows = stops.len() + usize::from(can_add);
        let top = DESK_HEAD + 10;
        let avail_h = (s.h - DESK_FOOT - 8).saturating_sub(top);
        let shown = (avail_h / ROW).max(1) as usize;
        let first = first_shown(total_rows, cursor, shown, 1);

        for (slot, idx) in (first..total_rows).take(shown).enumerate() {
            let y = top + slot as u32 * ROW;
            let lit = idx == cursor;
            let ink = s.desk_row((x, y, w, ROW), lit);
            let dim = if lit { rgb(0xd0d6de) } else { DESK_DIM };

            if let Some(&[r, g, b]) = stops.get(idx) {
                let sw = (x + 14, y + (ROW - 26) / 2, 26, 26);
                s.round(sw, 13, [r, g, b, 0xff]);
                s.stroke(sw, 13, 1.5, rgba(0xffffff, if lit { 0x90 } else { 0x35 }));
                s.etched(
                    (x + 52, y, w.saturating_sub(140), ROW),
                    &format!("Stop {}", idx + 1),
                    ink,
                    19.0,
                    Align::Left,
                    DESK_SHADE,
                    -1,
                );
                s.text(
                    (right - 14 - 84, y, 84, ROW),
                    &format!("#{r:02X}{g:02X}{b:02X}"),
                    dim,
                    15.0,
                    Align::Right,
                );
            } else {
                s.etched(
                    (x + 18, y, w.saturating_sub(36), ROW),
                    "+ Add color",
                    if lit { rgb(0xffffff) } else { rgb(0x5aaeff) },
                    19.0,
                    Align::Left,
                    DESK_SHADE,
                    -1,
                );
            }
        }

        s.scroll_thumb(
            (s.w - 10, top, 5, shown as u32 * ROW),
            first,
            shown,
            total_rows,
            rgba(0xffffff, 0x50),
        );
    }
}

/// Glowing thumbstick ring preview: soft radial halo + bright RGB ring + dark concave cap.
fn stick_ring(s: &mut Sheet, cx: u32, cy: u32, r: u32, [cr, cg, cb]: [u8; 3]) {
    let (fx, fy, fr) = (cx as f32, cy as f32, r as f32);
    let pad = r + 18;
    let x0 = cx.saturating_sub(pad);
    let y0 = cy.saturating_sub(pad);
    let side = 2 * pad;
    let cap_r = fr * 0.66;
    let ring_in = fr * 0.72;
    let ring_out = fr * 0.88;
    let ring_mid = (ring_in + ring_out) * 0.5;
    let ring_half = (ring_out - ring_in) * 0.5;

    s.shape(
        (x0, y0, side, side),
        move |px, py| (px - fx).hypot(py - fy) - (fr + 16.0),
        move |dx, dy| {
            let (px, py) = ((x0 + dx) as f32 + 0.5 - fx, (y0 + dy) as f32 + 0.5 - fy);
            let d = px.hypot(py);
            if d < cap_r {
                // Dark rubberized thumbstick cap with subtle concave shading.
                let shade = ((py / cap_r) * 0.5 + 0.5).clamp(0.0, 1.0);
                let base = mix(rgb(0x2a2e36), rgb(0x16181d), shade);
                if d > cap_r - 3.5 {
                    return mix(base, [cr, cg, cb, 0xff], 0.25);
                }
                return base;
            }
            if d >= ring_in && d <= ring_out {
                let edge = 1.0 - ((d - ring_mid).abs() / ring_half).clamp(0.0, 1.0);
                let boost = 0.75 + 0.25 * edge;
                return [
                    (f32::from(cr) * boost).min(255.0) as u8,
                    (f32::from(cg) * boost).min(255.0) as u8,
                    (f32::from(cb) * boost).min(255.0) as u8,
                    0xff,
                ];
            }
            if d > ring_out {
                let glow = (1.0 - (d - ring_out) / 16.0).clamp(0.0, 1.0).powi(2);
                return [cr, cg, cb, (glow * 140.0) as u8];
            }
            // Gap between cap and ring: dark bezel catching faint glow.
            [cr / 4, cg / 4, cb / 4, 0xff]
        },
    );
}

fn rainbow_bar(s: &mut Sheet, rect: Rect) {
    let (x0, y0, w, h) = rect;
    let r = (h / 2) as f32;
    let (fw, fh) = (w as f32, h as f32);
    s.shape(
        rect,
        move |px, py| {
            let lx = px - x0 as f32 - fw * 0.5;
            let ly = py - y0 as f32 - fh * 0.5;
            let qx = lx.abs() - (fw * 0.5 - r);
            let qy = ly.abs() - (fh * 0.5 - r);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
        },
        move |dx, _| {
            let hue = (dx as f32 / fw.max(1.0)) * 360.0;
            let [cr, cg, cb] = hsv_u8(hue.round() as u16, 100, 100);
            [cr, cg, cb, 0xff]
        },
    );
}

fn horiz_gradient_bar(s: &mut Sheet, rect: Rect, left: [u8; 4], right: [u8; 4]) {
    let (x0, y0, w, h) = rect;
    let r = (h / 2) as f32;
    let (fw, fh) = (w as f32, h as f32);
    s.shape(
        rect,
        move |px, py| {
            let lx = px - x0 as f32 - fw * 0.5;
            let ly = py - y0 as f32 - fh * 0.5;
            let qx = lx.abs() - (fw * 0.5 - r);
            let qy = ly.abs() - (fh * 0.5 - r);
            qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
        },
        move |dx, _| mix(left, right, (dx as f32 / fw.max(1.0)).clamp(0.0, 1.0)),
    );
}

pub fn hsv_u8(hue_deg: u16, sat_pct: u8, val_pct: u8) -> [u8; 3] {
    let h = f32::from(hue_deg % 360) / 60.0;
    let s = f32::from(sat_pct.min(100)) / 100.0;
    let v = f32::from(val_pct.min(100)) / 100.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((g + m) * 255.0).round().clamp(0.0, 255.0) as u8,
        ((b + m) * 255.0).round().clamp(0.0, 255.0) as u8,
    ]
}

pub fn rgb_to_hsv([r, g, b]: [u8; 3]) -> (u16, u8, u8) {
    let rf = f32::from(r) / 255.0;
    let gf = f32::from(g) / 255.0;
    let bf = f32::from(b) / 255.0;
    let max = rf.max(gf).max(bf);
    let min = rf.min(gf).min(bf);
    let d = max - min;
    let h = if d < 1e-5 {
        0.0
    } else if (max - rf).abs() < 1e-5 {
        60.0 * (((gf - bf) / d).rem_euclid(6.0))
    } else if (max - gf).abs() < 1e-5 {
        60.0 * (((bf - rf) / d) + 2.0)
    } else {
        60.0 * (((rf - gf) / d) + 4.0)
    };
    let s = if max < 1e-5 { 0.0 } else { d / max };
    (
        (h.round() as u16) % 360,
        (s * 100.0).round().clamp(0.0, 100.0) as u8,
        (max * 100.0).round().clamp(0.0, 100.0) as u8,
    )
}
