mod device;
mod motor;
mod power;
mod sim;
pub mod suspend;

pub use device::{
    has_bit, kernel_lines, motor_change, read_only, read_only_in, record_first_frame, rumble_node,
    trace_first_frame, uptime_seconds, usb_card, xbox_hidraw, xbox_rumble, DevicePlatform,
    SOUND_CARDS,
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
}

pub trait LidPolicy {
    fn on_close(&mut self);
    fn on_open(&mut self);
    fn timeout(&self) -> Duration;
}
