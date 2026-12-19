mod device;
mod motor;
mod power;
mod sim;
pub mod suspend;

pub use device::{
    anbernic_led_packet, has_bit, kernel_lines, motor_change, read_only, read_only_in,
    record_first_frame, rumble_node, trace_first_frame, uptime_seconds, usb_card, xbox_hidraw,
    xbox_rumble, DevicePlatform, SOUND_CARDS,
};
pub use motor::Motor;
pub use power::Power;
pub use sim::SimPlatform;
pub use suspend::{suspend_to_ram, WakeReason};

use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Charge {
    Unknown,
    Discharging,
    Charging,
    Full,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Battery {
    pub percent: u8,
    pub charge: Charge,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum LedState {
    Off,
    Running,
    Low,
    Charging,
    Charged,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum StickLedEffect {
    Off,
    #[default]
    Rainbow,
    Cycle,
    Solid,
    Breath,
    Pulse,
    Reactive,
}

pub type StickLedRing = [[u8; 3]; 8];

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct StickLedConfig {
    pub effect: StickLedEffect,
    /// Primary (and left-stick) RGB color.
    pub rgb: [u8; 3],
    /// Optional independent right-stick RGB color (defaults to `rgb` when `None`).
    pub rgb_right: Option<[u8; 3]>,
    /// Optional per-LED `(left[8], right[8])` colors for directional wave effects.
    pub rings: Option<(StickLedRing, StickLedRing)>,
}

impl StickLedConfig {
    pub const OFF: Self = Self {
        effect: StickLedEffect::Off,
        rgb: [0, 0, 0],
        rgb_right: None,
        rings: None,
    };

    pub const DEFAULT: Self = Self {
        effect: StickLedEffect::Rainbow,
        rgb: [0xb4, 0xd2, 0xff],
        rgb_right: None,
        rings: None,
    };

    pub fn right_rgb(self) -> [u8; 3] {
        self.rgb_right.unwrap_or(self.rgb)
    }
}

impl Default for StickLedConfig {
    fn default() -> Self {
        Self::DEFAULT
    }
}

pub trait Platform: Send {
    fn set_backlight(&mut self, step: u8);
    fn battery(&self) -> Option<Battery>;
    fn charge(&self) -> Charge;
    fn set_led(&mut self, state: LedState);
    fn poweroff(&mut self) -> !;
    fn restart(&mut self) -> !;
    fn root(&self) -> &Path;
    fn now(&self) -> i64;
    fn set_clock(&mut self, secs: i64);
    fn set_rumble(&mut self, strength: u16);

    fn relink_adb(&mut self) -> bool {
        false
    }

    fn headphones(&self) -> bool {
        false
    }

    fn card_read_only(&self) -> bool {
        false
    }

    fn card_log(&self) -> Option<PathBuf> {
        None
    }

    fn kernel_lines(&self) -> Vec<String> {
        Vec::new()
    }

    /// Enters hardware Suspend-to-RAM (S3), returning `(reason, elapsed_rtc_secs)`.
    fn suspend(&mut self, _timeout: Option<Duration>) -> (WakeReason, u64) {
        (WakeReason::Unsupported, 0)
    }

    /// Whether the handheld has a controllable analog stick LED ring (e.g. Pocket1, RG CubeXX,
    /// RG40XX H/V, TrimUI).
    fn has_stick_led(&self) -> bool {
        false
    }

    /// Whether the stick LED hardware supports custom RGB colors (Anbernic serial, TrimUI).
    fn has_stick_led_color(&self) -> bool {
        false
    }

    /// Sets the analog stick LED ring effect and color.
    fn set_stick_led(&mut self, _cfg: StickLedConfig) {}
}

pub trait LidPolicy {
    fn on_close(&mut self);
    fn on_open(&mut self);
    fn timeout(&self) -> Duration;
}
