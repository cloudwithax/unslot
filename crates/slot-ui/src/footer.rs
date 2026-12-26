use slot_gfx::{Canvas, Draw, TexId, OUT_H, OUT_W};

use crate::battery::{draw_gauge, Gauge, GAUGE_H};
use crate::draw::shift_down;
use crate::hud::{HUD_INK, PLATE_H};
use crate::plate::{UndoFace, HINT_H};
use crate::slot_chrome::MOUTH_H;
use crate::text;

pub const FOOTER_Y: f32 = OUT_H as f32 - MOUTH_H + (MOUTH_H - HINT_H as f32) / 2.0;
const FOOTER_MARGIN: f32 = 24.0;
const CORNER_MARGIN: f32 = 16.0;

#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub struct Printed {
    pub face: Option<TexId>,
    pub w: u32,
}

impl Printed {
    pub fn new(face: TexId, w: u32) -> Self {
        Printed {
            face: Some(face),
            w,
        }
    }
}

/// How big the network icons are drawn, and the room between them and the clock.
const NET_PX: f32 = 16.0;
const NET_GAP: f32 = 8.0;

/// The battery on the left; on the right the clock, and left of it an icon for each network
/// that is up, Wi-Fi then Bluetooth.
pub fn draw_footer(
    canvas: Canvas,
    gauge: Gauge,
    bolt: Option<TexId>,
    clock: Printed,
    net: &[TexId],
    ink: [u8; 3],
    out: &mut Vec<Draw>,
) {
    let start = out.len();
    let y = FOOTER_Y + (HINT_H as f32 - GAUGE_H) / 2.0;
    draw_gauge(FOOTER_MARGIN, y, gauge, bolt, ink, out);
    let clock_x = canvas.w - FOOTER_MARGIN - clock.w as f32;
    printed(clock_x, clock, out);
    let mut x = clock_x - NET_GAP;
    for &tex in net.iter().rev() {
        x -= NET_PX;
        out.push(Draw::Tex {
            x,
            y: FOOTER_Y + (HINT_H as f32 - NET_PX) / 2.0,
            w: NET_PX,
            h: NET_PX,
            tex,
            alpha: 1.0,
        });
        x -= NET_GAP / 2.0;
    }
    shift_down(&mut out[start..], canvas.extra());
}

const TAPE_H: u32 = 16;
const TAPE_YELLOW: [u8; 3] = [0xf7, 0xc8, 0x15];
const TAPE_BLACK: [u8; 3] = [0x14, 0x14, 0x14];
/// How wide each of the tape's stripes is, along it.
const STRIPE_W: u32 = 16;

/// Black and yellow hazard tape for a development build's footer, with `text` printed on a gap
/// in its stripes.
pub fn dev_tape_face(text: &str) -> UndoFace {
    let (w, h) = (OUT_W, TAPE_H);
    let printed = text::label_font().map(|font| {
        let layout = text::fit_as_written(font, text, w as f32 / 2.0, 13.0, 9.0);
        let width = text::line_width(font, text, layout.px, layout.tracking);
        (layout, width.ceil() as u32 + 2 * STRIPE_W)
    });
    let gap = printed.as_ref().map_or(0, |(_, gap)| *gap);
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let along = x + y;
            // The gap's ends lean with the stripes.
            let plain = (2 * along).abs_diff(w + h) < gap;
            let c = match plain || (along / STRIPE_W).is_multiple_of(2) {
                true => TAPE_YELLOW,
                false => TAPE_BLACK,
            };
            rgba.extend_from_slice(&[c[0], c[1], c[2], 255]);
        }
    }
    if let Some((layout, _)) = printed {
        text::draw_centred(&mut rgba, w, h, &layout, TAPE_BLACK);
    }
    UndoFace { rgba, w, h }
}

/// The tape along the canvas's bottom edge, for the footer's buttons to be drawn over.
pub fn draw_dev_tape(canvas: Canvas, tape: TexId, out: &mut Vec<Draw>) {
    out.push(Draw::Tex {
        x: 0.0,
        y: canvas.h - TAPE_H as f32,
        w: canvas.w,
        h: TAPE_H as f32,
        tex: tape,
        alpha: 1.0,
    });
}

pub fn draw_corners(
    canvas: Canvas,
    gauge: Gauge,
    bolt: Option<TexId>,
    clock: Printed,
    out: &mut Vec<Draw>,
) {
    let y = (PLATE_H - GAUGE_H) / 2.0;
    draw_gauge(CORNER_MARGIN, y, gauge, bolt, HUD_INK, out);
    let x = canvas.w - CORNER_MARGIN - clock.w as f32;
    draw_printed(x, (PLATE_H - HINT_H as f32) / 2.0, clock, out);
}

pub(crate) fn draw_printed(x: f32, y: f32, p: Printed, out: &mut Vec<Draw>) {
    if p.w == 0 {
        return;
    }
    let (w, h) = (p.w as f32, HINT_H as f32);
    out.push(match p.face {
        Some(tex) => Draw::Tex {
            x,
            y,
            w,
            h,
            tex,
            alpha: 1.0,
        },
        None => Draw::Rect {
            x,
            y,
            w,
            h,
            colour: [1.0, 1.0, 1.0, 0.08],
        },
    });
}

fn printed(x: f32, p: Printed, out: &mut Vec<Draw>) {
    draw_printed(x, FOOTER_Y, p, out);
}
