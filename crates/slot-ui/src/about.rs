//! The About screen's support panel, under the sticker: the version, the handheld, its OS, its
//! name and address on the network, the battery and how full the card is, for whoever is helping
//! with a bug report. Drawn whole into one picture each time a reading changes.

use slot_gfx::{Draw, TexId};
use slot_power::{Battery, Charge};

use crate::page::{label_left, label_right, rounded, DIM, INK};
use crate::plate::UndoFace;
use crate::slot_chrome::MOUTH_H;
use crate::sticker::{STICKER_H, STICKER_W};

/// What the panel shows, gathered by slot, which can read the card and the kernel.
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
pub const ABOUT_H: u32 = PAD_Y * 2 + ROW_H * LINES;

/// The sticker's black, so the panel reads as a second label on the same handheld.
const PLATE: [u8; 4] = [0x23, 0x1f, 0x20, 0xff];
const TRACK: [u8; 4] = [0x4a, 0x46, 0x47, 0xff];
const CORNER: u32 = 12;
const PAD_X: u32 = 18;
const PAD_Y: u32 = 8;
const ROW_H: u32 = 30;
const LINES: u32 = 5;
/// Room for the longest label, HOSTNAME, before its value.
const LABEL_W: u32 = 100;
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
    (x, PAD_Y + line * ROW_H, end)
}

pub fn about_face(info: &AboutInfo) -> UndoFace {
    let (w, h) = (ABOUT_W, ABOUT_H);
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    rounded(&mut rgba, w, (0, 0, w, h), CORNER, PLATE);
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

/// The gap between the sticker and the panel under it, before either is scaled.
const STACK_GAP: f32 = 12.0;
const STACK_MARGIN: f32 = 16.0;

/// How much the sticker and the panel are scaled to fit the canvas's width, and where the
/// sticker's top is: the two are centred together in the room above the slot.
fn stack(canvas: slot_gfx::Canvas) -> (f32, f32) {
    let room = canvas.w - 2.0 * STACK_MARGIN;
    let scale = (room / STICKER_W as f32).min(1.0);
    let tall = (STICKER_H as f32 + STACK_GAP + ABOUT_H as f32) * scale;
    let above = canvas.h - MOUTH_H;
    (scale, ((above - tall) / 2.0).max(0.0))
}

pub fn sticker_rect(canvas: slot_gfx::Canvas) -> (f32, f32, f32, f32) {
    let (scale, top) = stack(canvas);
    let (w, h) = (STICKER_W as f32 * scale, STICKER_H as f32 * scale);
    (
        canvas.centred(w.round()).round(),
        top.round(),
        w.round(),
        h.round(),
    )
}

pub fn about_rect(canvas: slot_gfx::Canvas) -> (f32, f32, f32, f32) {
    let (scale, top) = stack(canvas);
    let (w, h) = (ABOUT_W as f32 * scale, ABOUT_H as f32 * scale);
    let y = top + (STICKER_H as f32 + STACK_GAP) * scale;
    (
        canvas.centred(w.round()).round(),
        y.round(),
        w.round(),
        h.round(),
    )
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
