//! The About screen's reverse-side System Info sticker: sits behind the front UNS-102 sticker
//! and flips smoothly into view on X (and back around to the original sticker on X again).

use slot_gfx::{Draw, TexId};
use slot_power::{Battery, Charge};

use crate::page::{label_left, label_right, rounded, DIM, INK};
use crate::plate::UndoFace;
use crate::slot_chrome::MOUTH_H;
use crate::sticker::{STICKER_H, STICKER_W};

/// What the reverse side of the About sticker shows, gathered by slot.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct AboutInfo {
    pub version: String,
    pub device: String,
    pub os: String,
    pub hostname: String,
    /// The address Wi-Fi has, while it is connected.
    pub ip: Option<String>,
    pub battery: Option<Battery>,
    pub storage: Option<Storage>,
    /// Optional panel resolution, e.g. `"1024x768"`.
    pub display: Option<String>,
    /// Optional total/free memory reading, e.g. `"1.0 GB RAM"`.
    pub ram: Option<String>,
    /// Optional uptime reading, e.g. `"2h 14m"`.
    pub uptime: Option<String>,
}

/// How much of the card is used, in bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Storage {
    pub used: u64,
    pub total: u64,
}

impl Storage {
    /// How much of the meter is filled, 0 to 1.
    pub fn fraction(self) -> f32 {
        match self.total {
            0 => 0.0,
            total => (self.used as f64 / total as f64).clamp(0.0, 1.0) as f32,
        }
    }

    pub fn label(self) -> String {
        format!(
            "{} of {} used",
            size_label(self.used),
            size_label(self.total)
        )
    }
}

/// A size in the binary units slot's other size lines use, written GB and MB as cards are.
pub fn size_label(bytes: u64) -> String {
    match bytes {
        n if n >= 1 << 40 => format!("{:.1} TB", n as f64 / (1u64 << 40) as f64),
        n if n >= 1 << 30 => format!("{:.1} GB", n as f64 / (1u64 << 30) as f64),
        n => format!("{} MB", n.div_ceil(1 << 20)),
    }
}

pub fn battery_label(battery: Option<Battery>) -> String {
    let Some(b) = battery else {
        return "Unknown".into();
    };
    match b.charge {
        Charge::Charging => format!("{}% \u{b7} charging", b.percent),
        Charge::Full => format!("{}% \u{b7} full", b.percent),
        Charge::Discharging | Charge::Unknown => format!("{}%", b.percent),
    }
}

/// The panel's rows, each a label and what it reads, in reading order: left then right where
/// two share a line.
pub fn about_rows(info: &AboutInfo) -> [(&'static str, String); 7] {
    [
        ("VERSION", info.version.clone()),
        ("HOSTNAME", info.hostname.clone()),
        ("DEVICE", info.device.clone()),
        ("OS", info.os.clone()),
        ("BATTERY", battery_label(info.battery)),
        (
            "IP",
            info.ip.clone().unwrap_or_else(|| "Not connected".into()),
        ),
        (
            "STORAGE",
            info.storage
                .map_or_else(|| "Unknown".into(), Storage::label),
        ),
    ]
}

pub const ABOUT_W: u32 = STICKER_W;
pub const ABOUT_H: u32 = STICKER_H;

/// The sticker's matte black backing, with a crisp silver-grey trim border like a physical label.
const PLATE: [u8; 4] = [0x23, 0x1f, 0x20, 0xff];
const BORDER: [u8; 4] = [0x54, 0x50, 0x52, 0xff];
const RULE: [u8; 4] = [0x3d, 0x39, 0x3a, 0xff];
const TRACK: [u8; 4] = [0x4a, 0x46, 0x47, 0xff];
const CORNER: u32 = 12;
const PAD_X: u32 = 20;
const HEADER_Y: u32 = 10;
const HEADER_H: u32 = 24;
const RULE_Y: u32 = 38;
const BODY_Y: u32 = 46;
const ROW_H: u32 = 34;
const LINES: u32 = 5;
/// Room for the longest label, HOSTNAME, before its value.
const LABEL_W: u32 = 96;
const LABEL_PX: f32 = 13.0;
const VALUE_PX: f32 = 18.0;
const METER_H: u32 = 10;
const METER_GAP: u32 = 14;

/// Which line each text row sits on, and whether it takes a half of it or all of it. The
/// storage row, last, has the bottom line to itself.
const PLACES: [(u32, Half); 6] = [
    (0, Half::Left),
    (0, Half::Right),
    (1, Half::Whole),
    (2, Half::Whole),
    (3, Half::Left),
    (3, Half::Right),
];

#[derive(Clone, Copy)]
enum Half {
    Left,
    Right,
    Whole,
}

/// Where a row's value goes: its left, top and right.
fn place(line: u32, half: Half) -> (u32, u32, u32) {
    let (mid, right) = (ABOUT_W / 2, ABOUT_W - PAD_X);
    let (x, end) = match half {
        Half::Left => (PAD_X, mid - PAD_X / 2),
        Half::Right => (mid + PAD_X / 2, right),
        Half::Whole => (PAD_X, right),
    };
    (x, BODY_Y + line * ROW_H, end)
}

pub fn about_face(info: &AboutInfo) -> UndoFace {
    let (w, h) = (ABOUT_W, ABOUT_H);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    // Outer subtle trim edge + inner matte sticker body.
    rounded(&mut rgba, w, (0, 0, w, h), CORNER, BORDER);
    rounded(
        &mut rgba,
        w,
        (2, 2, w - 4, h - 4),
        CORNER.saturating_sub(2),
        PLATE,
    );

    // Reverse-side technical header bar (matching the front sticker's industrial aesthetic).
    label_left(
        &mut rgba,
        w,
        (PAD_X, HEADER_Y, 220, HEADER_H),
        "SYSTEM INFO",
        INK,
        13.5,
    );
    let mut meta_parts: Vec<String> = vec!["UNS-102 // REV".into()];
    if let Some(d) = &info.display {
        meta_parts.push(d.clone());
    }
    if let Some(r) = &info.ram {
        meta_parts.push(r.clone());
    }
    if let Some(u) = &info.uptime {
        meta_parts.push(u.clone());
    }
    let meta = meta_parts.join(" \u{b7} ");
    label_right(
        &mut rgba,
        w,
        (PAD_X + 160, HEADER_Y, w - PAD_X * 2 - 160, HEADER_H),
        &meta,
        DIM,
        12.5,
    );
    // Crisp hairline divider beneath the technical header.
    for x in PAD_X..(w - PAD_X) {
        let i = ((RULE_Y * w + x) * 4) as usize;
        rgba[i..i + 4].copy_from_slice(&RULE);
    }

    let [rows @ .., (storage_label, storage_value)] = about_rows(info);
    let label = |rgba: &mut [u8], (x, y): (u32, u32), name: &str| {
        // The small capitals sit a pixel low, so their foot meets the value's baseline.
        label_left(rgba, w, (x, y + 1, LABEL_W, ROW_H), name, DIM, LABEL_PX);
        x + LABEL_W
    };
    for ((name, value), (line, half)) in rows.iter().zip(PLACES) {
        let (x, y, end) = place(line, half);
        let value_x = label(&mut rgba, (x, y), name);
        let row = (value_x, y, end - value_x, ROW_H);
        label_left(&mut rgba, w, row, value, INK, VALUE_PX);
    }

    let (x, y, end) = place(LINES - 1, Half::Whole);
    let value_x = label(&mut rgba, (x, y), storage_label);
    let row = (value_x, y, end - value_x, ROW_H);
    let set = label_right(&mut rgba, w, row, &storage_value, INK, VALUE_PX);
    if let Some(storage) = info.storage {
        let track_w = (end - value_x).saturating_sub(set + METER_GAP);
        let track = (value_x, y + (ROW_H - METER_H) / 2, track_w, METER_H);
        meter(&mut rgba, w, track, storage.fraction());
    }
    UndoFace { rgba, w, h }
}

/// A rounded track, filled from the left as far as `fraction`. A sliver of use still shows as
/// a round cap rather than nothing.
fn meter(rgba: &mut [u8], face_w: u32, (x, y, w, h): (u32, u32, u32, u32), fraction: f32) {
    if w < h {
        return;
    }
    // `rounded` wants a pixel of straight edge between the corners, even on the shortest fill.
    let r = (h - 1) / 2;
    rounded(rgba, face_w, (x, y, w, h), r, TRACK);
    if fraction <= 0.0 {
        return;
    }
    let fill = ((w as f32 * fraction).round() as u32).clamp(h, w);
    rounded(rgba, face_w, (x, y, fill, h), r, INK);
}

const STACK_MARGIN: f32 = 16.0;

/// Scales the single About sticker (`660x228`) to fit the canvas width and centres it in the
/// room above the slot. The System Info face sits on the reverse side of the exact same rect.
fn centred_sticker(canvas: slot_gfx::Canvas) -> (f32, f32) {
    let room = canvas.w - 2.0 * STACK_MARGIN;
    let scale = (room / STICKER_W as f32).min(1.0);
    let tall = STICKER_H as f32 * scale;
    let above = canvas.h - MOUTH_H;
    (scale, ((above - tall) / 2.0).max(0.0))
}

pub fn sticker_rect(canvas: slot_gfx::Canvas) -> (f32, f32, f32, f32) {
    let (scale, top) = centred_sticker(canvas);
    let (w, h) = (STICKER_W as f32 * scale, STICKER_H as f32 * scale);
    (
        canvas.centred(w.round()).round(),
        top.round(),
        w.round(),
        h.round(),
    )
}

pub fn about_rect(canvas: slot_gfx::Canvas) -> (f32, f32, f32, f32) {
    sticker_rect(canvas)
}

pub fn draw_about(canvas: slot_gfx::Canvas, face: Option<TexId>, out: &mut Vec<Draw>) {
    let Some(tex) = face else {
        return;
    };
    let (x, y, w, h) = about_rect(canvas);
    out.push(Draw::Tex {
        x,
        y,
        w,
        h,
        tex,
        alpha: 1.0,
    });
}

/// Draws the About sticker flipping smoothly in 3D perspective between its front label
/// (`flip = 0.0`) and its reverse System Info side (`flip = 1.0`), both ways.
pub fn draw_flipping_sticker(
    canvas: slot_gfx::Canvas,
    front: Option<TexId>,
    back: Option<TexId>,
    flip: f32,
    out: &mut Vec<Draw>,
) {
    let t = flip.clamp(0.0, 1.0);
    let eased = t * t * (3.0 - 2.0 * t);
    let theta = eased * std::f32::consts::PI;
    let cos = theta.cos();
    let sin = theta.sin();
    let tex = if cos >= 0.0 {
        front.or(back)
    } else {
        back.or(front)
    };
    let Some(tex) = tex else {
        return;
    };
    let (x, y, w, h) = sticker_rect(canvas);
    let scale_x = cos.abs().max(0.015);
    let lift = sin * 8.0;
    let draw_w = (w * scale_x).max(2.0);
    let draw_x = x + (w - draw_w) / 2.0;
    let draw_y = y - lift;

    // Soft cast shadow beneath the sticker as it lifts off the screen during the turn.
    if sin > 0.02 {
        out.push(Draw::Rect {
            x: draw_x + 4.0,
            y: y + 8.0 + sin * 6.0,
            w: draw_w,
            h,
            colour: [0.0, 0.0, 0.0, sin * 0.28],
        });
    }

    out.push(Draw::Tex {
        x: draw_x,
        y: draw_y,
        w: draw_w,
        h,
        tex,
        alpha: 1.0,
    });

    // Shading curve as the face angles away from the overhead light toward 90 degrees.
    let shade = (1.0 - scale_x) * 0.42;
    if shade > 0.01 {
        out.push(Draw::Rect {
            x: draw_x,
            y: draw_y,
            w: draw_w,
            h,
            colour: [0.0, 0.0, 0.0, shade],
        });
    }
    // Thin bright edge gleam right as the physical card passes edge-on.
    if sin > 0.88 {
        let gleam = ((sin - 0.88) / 0.12).clamp(0.0, 1.0) * 0.55;
        out.push(Draw::Rect {
            x: draw_x + draw_w / 2.0 - 1.5,
            y: draw_y + 4.0,
            w: 3.0,
            h: h - 8.0,
            colour: [0.95, 0.94, 0.90, gleam],
        });
    }
}
