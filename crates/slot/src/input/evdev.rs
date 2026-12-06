use std::path::{Path, PathBuf};

use slot_input::{Btn, RawEvent};

pub const EVENT_BYTES: usize = 24;

pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_SW: u16 = 0x05;
pub const SW_LID: u16 = 0x00;

pub const EV_ABS: u16 = 0x03;
pub const ABS_X: u16 = 0x00;
pub const ABS_Y: u16 = 0x01;
pub const ABS_RX: u16 = 0x03;
pub const ABS_RY: u16 = 0x04;
pub const ABS_HAT0X: u16 = 0x10;
pub const ABS_HAT0Y: u16 = 0x11;
pub const ABS_GAS: u16 = 0x09;
pub const ABS_BRAKE: u16 = 0x0a;
pub const ABS_LSX: u16 = 0x02;
pub const ABS_LSY: u16 = 0x03;
pub const ABS_Z: u16 = 0x02;
pub const ABS_RZ: u16 = 0x05;

/// How far the stick, scaled to i16, tilts before it counts as a d-pad press: half way.
pub const STICK_DEADZONE: i32 = i16::MAX as i32 / 2;

const LEFT_STICK_TARGETS: [&str; 8] = [
    "rg34xxsp",
    "rg35xxh",
    "rg35xxpro",
    "rg40xxh",
    "rg40xxv",
    "rgcubexx",
    // TrimUI's A133P handhelds, as System/a133p/launch.sh names them.
    "smartpro",
    "brickpro",
];

/// Whether the handheld `target` names has a left stick.
pub fn has_left_stick(target: &str) -> bool {
    LEFT_STICK_TARGETS.contains(&target)
}

const BUS_USB: u16 = 0x03;
const BUS_BLUETOOTH: u16 = 0x05;

/// The d-pad hat, and the left stick standing in for it while steering with it is on. The hat
/// wins an axis while it is held.
#[derive(Default)]
pub struct Hat {
    hat: [i32; 2],
    stick: [i32; 2],
    steers: bool,
}

impl Hat {
    pub fn steer_with_stick(&mut self, on: bool) {
        self.steers = on;
    }

    /// Feeds only genuine hat events (`ABS_HAT0X`/`ABS_HAT0Y`), avoiding any collision between
    /// raw `ABS_Z` (0x02) trigger axes and the synthetic `ABS_LSX` (0x02) code used for scaled
    /// stick steering.
    pub fn feed_hat(&mut self, ev: Ev) -> Vec<RawEvent> {
        match ev.code {
            ABS_HAT0X | ABS_HAT0Y => self.feed(ev),
            _ => Vec::new(),
        }
    }

    pub fn feed(&mut self, ev: Ev) -> Vec<RawEvent> {
        let tilt = |v: i32| match v {
            v if v > STICK_DEADZONE => 1,
            v if v < -STICK_DEADZONE => -1,
            _ => 0,
        };
        let steer = |v: i32| if self.steers { tilt(v) } else { 0 };
        let (axis, from_stick, value) = match ev.code {
            ABS_HAT0X => (0, false, ev.value.signum()),
            ABS_HAT0Y => (1, false, ev.value.signum()),
            ABS_LSX => (0, true, steer(ev.value)),
            ABS_LSY => (1, true, steer(ev.value)),
            _ => return Vec::new(),
        };
        let was = self.held(axis);
        match from_stick {
            true => self.stick[axis] = value,
            false => self.hat[axis] = value,
        }
        let now = self.held(axis);
        if now == was {
            return Vec::new();
        }
        let ends = [[Btn::Left, Btn::Right], [Btn::Up, Btn::Down]][axis];
        let btn = |v: i32| ends[usize::from(v > 0)];
        let mut out = Vec::new();
        if was != 0 {
            out.push(RawEvent::Up(btn(was)));
        }
        if now != 0 {
            out.push(RawEvent::Down(btn(now)));
        }
        out
    }

    fn held(&self, axis: usize) -> i32 {
        match self.hat[axis] {
            0 => self.stick[axis],
            hat => hat,
        }
    }
}

/// A pad's analog triggers, as L2 and R2, held past half their pull: LT on brake and RT on gas as
/// the Xbox Wireless Controller has them, or on whichever two axes `on` is given.
pub struct Triggers {
    codes: [u16; 2],
    half: [i32; 2],
    held: [bool; 2],
}

impl Triggers {
    /// From how far each pulls: brake's then gas's.
    pub fn new(max: [i32; 2]) -> Triggers {
        Triggers::on([ABS_BRAKE, ABS_GAS], max)
    }

    /// L2 on the first of `codes` and R2 on the second, each pulling as far as its `max`.
    pub fn on(codes: [u16; 2], max: [i32; 2]) -> Triggers {
        Triggers::on_ranges(codes, max.map(|m| (0, m)))
    }

    /// L2 on the first of `codes` and R2 on the second, using the true `(min, max)` midpoint
    /// reported by the kernel (handling `0..255`, `0..1023`, and `-32768..32767` triggers alike).
    pub fn on_ranges(codes: [u16; 2], ranges: [(i32, i32); 2]) -> Triggers {
        Triggers {
            codes,
            half: ranges.map(|(min, max)| {
                let (lo, hi) = (i64::from(min.min(max)), i64::from(min.max(max)));
                (lo + (hi - lo) / 2) as i32
            }),
            held: [false; 2],
        }
    }

    /// Whether `code` is one of the two trigger axes.
    pub fn takes(&self, code: u16) -> bool {
        self.codes.contains(&code)
    }

    pub fn feed(&mut self, ev: Ev) -> Option<RawEvent> {
        let (i, btn) = match ev.code {
            c if c == self.codes[0] => (0, Btn::L2),
            c if c == self.codes[1] => (1, Btn::R2),
            _ => return None,
        };
        let now = ev.value > self.half[i];
        if now == self.held[i] {
            return None;
        }
        self.held[i] = now;
        Some(if now {
            RawEvent::Down(btn)
        } else {
            RawEvent::Up(btn)
        })
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Ev {
    pub kind: u16,
    pub code: u16,
    pub value: i32,
}

pub fn decode(bytes: &[u8]) -> Option<Ev> {
    let packet: &[u8; EVENT_BYTES] = bytes.get(..EVENT_BYTES)?.try_into().ok()?;
    Some(Ev {
        kind: u16::from_le_bytes([packet[16], packet[17]]),
        code: u16::from_le_bytes([packet[18], packet[19]]),
        value: i32::from_le_bytes([packet[20], packet[21], packet[22], packet[23]]),
    })
}

pub fn to_raw(ev: Ev) -> Option<RawEvent> {
    let btn = match ev.kind {
        EV_KEY => code_to_btn(ev.code)?,
        EV_SW if ev.code == SW_LID => Btn::Lid,
        _ => return None,
    };
    match ev.value {
        0 => Some(RawEvent::Up(btn)),
        1 => Some(RawEvent::Down(btn)),
        _ => None,
    }
}

pub fn code_to_btn(code: u16) -> Option<Btn> {
    Some(match code {
        0x130 => Btn::A,
        0x131 => Btn::B,
        0x132 => Btn::Y,
        0x133 => Btn::X,
        0x134 => Btn::L1,
        0x135 => Btn::R1,
        0x136 => Btn::Select,
        0x137 => Btn::Start,
        0x138 => Btn::Menu,
        0x13a => Btn::L2,
        0x13b => Btn::R2,
        // The stick clicks on the stick models, under codes the kernel header names otherwise.
        0x139 => Btn::L3,
        0x13c => Btn::R3,
        115 => Btn::VolUp,
        114 => Btn::VolDown,
        116 => Btn::Power,
        _ => return None,
    })
}

/// `ev` as a button of a Bluetooth or USB pad.
pub fn pad_to_raw(ev: Ev) -> Option<RawEvent> {
    if ev.kind != EV_KEY {
        return None;
    }
    let btn = pad_code_to_btn(ev.code)?;
    match ev.value {
        0 => Some(RawEvent::Up(btn)),
        1 => Some(RawEvent::Down(btn)),
        _ => None,
    }
}

/// Picks the analog trigger axes for an external USB or Bluetooth gamepad from its `abs`
/// capability bitmap, avoiding any axis already claimed by `sticks`.
pub fn trigger_axes_for_pad(abs: &str, sticks: Option<[u16; 4]>) -> Option<[u16; 2]> {
    let taken = |code: u16| sticks.is_some_and(|axes| axes.contains(&code));
    if has_bit(abs, ABS_BRAKE) && has_bit(abs, ABS_GAS) && !taken(ABS_BRAKE) && !taken(ABS_GAS) {
        return Some([ABS_BRAKE, ABS_GAS]);
    }
    if has_bit(abs, ABS_Z) && has_bit(abs, ABS_RZ) && !taken(ABS_Z) && !taken(ABS_RZ) {
        return Some([ABS_Z, ABS_RZ]);
    }
    None
}

/// Whether a USB pad has only `ABS_X` and `ABS_Y` (no hat and no second stick/triggers), like
/// classic 2-axis USB NES/SNES/DragonRise controllers that report their d-pad on X and Y.
pub fn is_two_axis_dpad(abs: &str) -> bool {
    has_bit(abs, ABS_X)
        && has_bit(abs, ABS_Y)
        && !has_bit(abs, ABS_HAT0X)
        && !has_bit(abs, ABS_HAT0Y)
        && !has_bit(abs, ABS_Z)
        && !has_bit(abs, ABS_RX)
        && !has_bit(abs, ABS_RY)
        && !has_bit(abs, ABS_RZ)
}

/// A Bluetooth or USB pad's button, by the codes Linux gives a gamepad. The face buttons go by
/// the letters an Xbox pad prints on them, so its bottom button is A.
pub fn pad_code_to_btn(code: u16) -> Option<Btn> {
    Some(match code {
        0x130 => Btn::A,
        0x131 => Btn::B,
        0x133 => Btn::X,
        0x134 => Btn::Y,
        0x136 => Btn::L1,
        0x137 => Btn::R1,
        0x138 => Btn::L2,
        0x139 => Btn::R2,
        0x13a | 158 => Btn::Select,
        0x13b => Btn::Start,
        0x13c | 172 => Btn::Menu,
        0x13d => Btn::L3,
        0x13e => Btn::R3,
        // Digital d-pad buttons (Switch Pro, DualSense, Nintendo/8BitDo D-Input).
        0x220 => Btn::Up,
        0x221 => Btn::Down,
        0x222 => Btn::Left,
        0x223 => Btn::Right,
        // Generic USB HID joystick buttons (DragonRise, iBuffalo, retro USB pads).
        0x120 => Btn::A,
        0x121 => Btn::B,
        0x122 => Btn::X,
        0x123 => Btn::Y,
        0x124 => Btn::L1,
        0x125 => Btn::R1,
        0x126 => Btn::L2,
        0x127 => Btn::R2,
        0x128 => Btn::Select,
        0x129 => Btn::Start,
        0x12a => Btn::L3,
        0x12b => Btn::R3,
        115 => Btn::VolUp,
        114 => Btn::VolDown,
        _ => return None,
    })
}

/// The name trimui_inputd gives the pad it makes of a TrimUI handheld's own buttons. It says it
/// is a wired Xbox 360 pad, on the USB bus, so it is told from one by its name.
pub const TRIMUI_PAD: &str = "TRIMUI Player1";

/// `ev` as a button of a TrimUI handheld's own pad.
pub fn trimui_to_raw(ev: Ev) -> Option<RawEvent> {
    if ev.kind != EV_KEY {
        return None;
    }
    let btn = trimui_code_to_btn(ev.code)?;
    match ev.value {
        0 => Some(RawEvent::Up(btn)),
        1 => Some(RawEvent::Down(btn)),
        _ => None,
    }
}

/// A TrimUI handheld's button, by the code trimui_inputd sends. Its face buttons send an Xbox
/// pad's codes by where they sit, so the bottom one, printed B, sends the Xbox A's. The Brick's
/// two front keys come as the stick clicks, the Brick Pro's Home as a second Menu, and the
/// volume keys, on the Brick and the Brick Pro, on this pad too.
pub fn trimui_code_to_btn(code: u16) -> Option<Btn> {
    Some(match code {
        0x130 => Btn::B,
        0x131 => Btn::A,
        0x133 => Btn::Y,
        0x134 => Btn::X,
        0x136 => Btn::L1,
        0x137 => Btn::R1,
        0x13a => Btn::Select,
        0x13b => Btn::Start,
        0x13c => Btn::Menu,
        0x13d => Btn::L3,
        0x13e => Btn::R3,
        172 => Btn::Menu,
        115 => Btn::VolUp,
        114 => Btn::VolDown,
        _ => return None,
    })
}

/// Whether `node` is trimui_inputd's pad.
pub fn is_trimui_pad(sys: &Path, node: &Path) -> bool {
    node.file_name()
        .and_then(|n| std::fs::read_to_string(sys.join(n).join("device/name")).ok())
        .is_some_and(|name| name.trim() == TRIMUI_PAD)
}

/// Whether `node` is a pad paired or plugged in, not the handheld's own buttons (which are on
/// the host bus) and not a USB audio headset or keyboard media device (which lacks gamepad keys).
pub fn is_pad(sys: &Path, node: &Path) -> bool {
    let Some(name) = node.file_name() else {
        return false;
    };
    let dev = sys.join(name).join("device");
    let bus_ok = std::fs::read_to_string(dev.join("id/bustype"))
        .ok()
        .and_then(|bus| u16::from_str_radix(bus.trim(), 16).ok())
        .is_some_and(|bus| bus == BUS_USB || bus == BUS_BLUETOOTH);
    if !bus_ok {
        return false;
    }
    let keys = std::fs::read_to_string(dev.join("capabilities/key")).unwrap_or_default();
    GAMEPAD_KEYS.iter().any(|&bit| has_bit(&keys, bit))
}

const GAMEPAD_KEYS: [u16; 14] = [
    0x120, 0x121, 0x130, 0x131, 0x132, 0x133, 0x134, 0x136, 0x137, 0x13a, 0x13b, 0x220, 0x221,
    0x222,
];

const WANTED: [u16; 17] = [
    0x120, 0x130, 0x131, 0x132, 0x133, 0x134, 0x135, 0x136, 0x137, 0x138, 0x13a, 0x13b, 0x162,
    0x220, 115, 114, 116,
];

pub use slot_power::has_bit;

pub fn pick_devices(dev: &Path, sys: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dev) else {
        return Vec::new();
    };
    let mut nodes: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("event"))
        })
        .collect();
    nodes.sort();
    nodes.retain(|node| {
        let Some(name) = node.file_name() else {
            return false;
        };
        wanted_node(&sys.join(name).join("device"))
    });
    nodes
}

fn wanted_node(device: &Path) -> bool {
    let cap = |file: &str| std::fs::read_to_string(device.join("capabilities").join(file));
    let keys = cap("key").unwrap_or_default();
    let lid = cap("sw").is_ok_and(|sw| has_bit(&sw, SW_LID));
    lid || WANTED.iter().any(|bit| has_bit(&keys, *bit))
}

pub fn device_name(sys: &Path, node: &Path) -> String {
    node.file_name()
        .and_then(|n| std::fs::read_to_string(sys.join(n).join("device/name")).ok())
        .map(|n| n.trim().to_string())
        .unwrap_or_else(|| node.display().to_string())
}
