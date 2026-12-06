use std::fmt;
use std::os::fd::OwnedFd;
use std::path::Path;

use crate::link::Link;
use crate::rumble::Rumble;

pub const GBA_W: u32 = 240;
pub const GBA_H: u32 = 160;

#[derive(Copy, Clone, Default, PartialEq, Eq, Debug)]
pub struct ButtonMask(pub u16);

impl ButtonMask {
    pub const B: u16 = 1 << 0;
    pub const Y: u16 = 1 << 1;
    pub const SELECT: u16 = 1 << 2;
    pub const START: u16 = 1 << 3;
    pub const UP: u16 = 1 << 4;
    pub const DOWN: u16 = 1 << 5;
    pub const LEFT: u16 = 1 << 6;
    pub const RIGHT: u16 = 1 << 7;
    pub const A: u16 = 1 << 8;
    pub const X: u16 = 1 << 9;
    pub const L: u16 = 1 << 10;
    pub const R: u16 = 1 << 11;
    pub const L2: u16 = 1 << 12;
    pub const R2: u16 = 1 << 13;
    pub const L3: u16 = 1 << 14;
    pub const R3: u16 = 1 << 15;

    pub fn turbo(self, frame: u32) -> ButtonMask {
        let mut mask = self.0 & !(Self::X | Self::Y);
        if (frame / 3).is_multiple_of(2) {
            if self.0 & Self::X != 0 {
                mask |= Self::A;
            }
            if self.0 & Self::Y != 0 {
                mask |= Self::B;
            }
        }
        ButtonMask(mask)
    }
}

/// One port's sticks as libretro reads them: left x, left y, right x, right y, each
/// -0x8000..=0x7fff with up and left negative.
pub type Sticks = [i16; 4];

/// The most of a machine's RAM a netplay desync check reads: every system's that netplay runs,
/// and no more than a check can afford to walk each frame it is made on.
const SUM_BYTES: usize = 2 << 20;

/// A sum of `bytes` for a netplay pair to compare, which only ever meets another of its own:
/// FNV-1a, folded to 32 bits, with no claim to being a hash worth keeping.
fn sum(bytes: &[u8]) -> u32 {
    let mut h = 0xcbf2_9ce4_8422_2325u64;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    (h ^ (h >> 32)) as u32
}

/// A setting a core declares, for the player to change from the core options page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreOption {
    pub key: String,
    /// What the core calls it.
    pub label: String,
    /// What it may be set to, the core's default first.
    pub values: Vec<String>,
    pub value: String,
}

/// A frame's picture left where the GPU put it, in memory another process can map: which of the
/// buffers it is in, and the buffers, XRGB8888 top row first, when they are new.
pub struct SharedFrame {
    pub index: usize,
    pub buffers: Option<Vec<OwnedFd>>,
}

/// A frame's picture left in memory of the core's own, which another process can map and its GPU
/// draw from: which set of buffers holds it, which of them, its size, and the buffers themselves
/// when the caller wants them.
pub struct CorePicture {
    /// Which set of buffers the picture is in, a new number each time the buffers change, so a
    /// frontend drawing one of them knows the ones it holds are stale.
    pub generation: u64,
    /// Which of the set's buffers holds the newest frame.
    pub index: usize,
    pub width: u32,
    pub height: u32,
    /// The buffers, one frame each, XRGB8888 top row first, when they were asked for; the same
    /// fds may be asked for again until the generation changes.
    pub fds: Option<Vec<OwnedFd>>,
}

#[derive(Copy, Clone, Debug, PartialEq)]
pub struct AvInfo {
    pub fps: f64,
    pub sample_rate: f64,
}

#[derive(Debug)]
pub enum CoreError {
    Io(std::io::Error),
    Load(String),
    Unsupported(String),
    State(String),
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CoreError::Io(e) => write!(f, "io: {e}"),
            CoreError::Load(m) => write!(f, "load: {m}"),
            CoreError::Unsupported(m) => write!(f, "unsupported: {m}"),
            CoreError::State(m) => write!(f, "state: {m}"),
        }
    }
}

impl std::error::Error for CoreError {}

impl From<std::io::Error> for CoreError {
    fn from(e: std::io::Error) -> Self {
        CoreError::Io(e)
    }
}

pub trait RetroCore: Send {
    fn load(&mut self, rom: &Path) -> Result<(), CoreError>;
    fn run_frame(&mut self, input: ButtonMask);
    /// Runs a frame, letting a core that can go on with it while slot shows the last one do so:
    /// its picture, sound and state are then the frame before's until the next call.
    fn run_frame_overlapped(&mut self, input: ButtonMask) {
        self.run_frame(input);
    }
    fn run_frame_linked(&mut self, p1: ButtonMask, _p2: ButtonMask) {
        self.run_frame(p1);
    }
    fn set_option(&mut self, _key: &str, _value: &str) {}
    /// The settings the core declares, as they stand, in the order it gave them.
    fn core_options(&self) -> Vec<CoreOption> {
        Vec::new()
    }
    fn set_frame_skip(&mut self, _skip: bool) {}
    fn video_xrgb8888(&self) -> &[u8];
    /// Where the last frame's picture is, for a core that can leave it in memory another process
    /// maps rather than copy it into `video_xrgb8888`; asking has it do so from the next frame on.
    fn shared_frame(&mut self) -> Option<SharedFrame> {
        None
    }
    /// The last frame's picture, for a core that leaves it in memory of another process's, which
    /// a frontend can draw where it is rather than take a copy of it. `fds` asks for the buffers
    /// along with it, which is one map per generation of them. None for the cores whose last
    /// frame is only in this process's own memory.
    fn picture(&mut self, _fds: bool) -> Option<CorePicture> {
        None
    }
    /// The width and height of what `video_xrgb8888` holds.
    fn video_size(&self) -> (u32, u32) {
        (GBA_W, GBA_H)
    }
    /// How wide the picture should look against its height, or None when it is drawn into the
    /// Game Boy's fixed 240x160 canvas and the frontend places it by the platform's own rules.
    fn display_aspect(&self) -> Option<f32> {
        None
    }
    /// How far the picture should be turned for display, in quarter turns counter-clockwise.
    fn rotation(&self) -> u32 {
        0
    }
    fn set_sticks(&mut self, _port: usize, _sticks: Sticks) {}
    fn disk_count(&self) -> u32 {
        0
    }
    fn disk_index(&self) -> u32 {
        0
    }
    fn set_disk(&mut self, _index: u32) -> Result<(), CoreError> {
        Err(CoreError::Unsupported(
            "the core has no disk control".into(),
        ))
    }
    /// Gives the core the game's cheats, each as whether it is on and its code, in place of
    /// any it had. A core with no cheats ignores them.
    fn set_cheats(&mut self, _cheats: &[(bool, String)]) {}
    fn take_audio(&mut self) -> Vec<i16>;
    fn serialize(&mut self) -> Result<Vec<u8>, CoreError>;
    /// How long a state is, for a core that can write one straight into memory it is given with
    /// `serialize_to`. None leaves `serialize` to make one.
    fn state_size(&mut self) -> Option<usize> {
        None
    }
    /// As `serialize`, into `buf`, which is `state_size` long.
    fn serialize_to(&mut self, _buf: &mut [u8]) -> Result<(), CoreError> {
        Err(CoreError::Unsupported(
            "the core makes its own state".into(),
        ))
    }
    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError>;
    /// Optional hook called before `load()`: a standalone emulator that accepts a savestate on its
    /// command line can stage `data` (e.g. in RAM tmpfs) and boot straight into it, returning
    /// `true` so `unserialize` does not need to run again after boot.
    fn preload_resume(&mut self, _data: &[u8]) -> bool {
        false
    }
    fn save_ram(&self) -> Option<Vec<u8>>;
    fn load_save_ram(&mut self, data: &[u8]) -> Result<(), CoreError>;
    fn av_info(&self) -> AvInfo;
    fn rumble(&self) -> Rumble {
        Rumble::default()
    }
    fn net(&self) -> Link {
        Link::default()
    }
    fn start_link(&mut self, _client_id: u16) {}
    fn pump_link(&mut self) {}
    fn stop_link(&mut self) {}
    /// The core's own name and version, as its `retro_get_system_info` gives them, for a netplay
    /// peer to check it is running the same core. Empty where the core does not run here.
    fn core_id(&self) -> (String, String) {
        (String::new(), String::new())
    }
    /// Sets the core's second port up for a pad, for the netplay session that gives it to the
    /// other device. Cores that read only port 0 are unaffected by it.
    fn use_second_port(&mut self) {}
    /// A sum of the machine's RAM, for a netplay peer to compare: two machines stepped over the
    /// same frames from the same state have the same memory, and one that has drifted apart does
    /// not. None for a core that exposes no system RAM.
    fn ram_sum(&mut self) -> Option<u32> {
        let (data, len) = self.memory_region(crate::ffi::MEMORY_SYSTEM_RAM)?;
        let len = len.min(SUM_BYTES);
        if data.is_null() || len == 0 {
            return None;
        }
        // The core's own memory, which outlives this call.
        Some(sum(unsafe { std::slice::from_raw_parts(data, len) }))
    }
    /// The core's libretro memory map (descriptors, count) for RetroAchievements; null if none.
    fn memory_map(&self) -> (*const std::ffi::c_void, u32) {
        (std::ptr::null(), 0)
    }
    /// retro_get_memory_data/size for a libretro memory id.
    fn memory_region(&mut self, _id: u32) -> Option<(*mut u8, usize)> {
        None
    }
    /// Whether the core has stopped for good, as one in a host process has once the host dies.
    fn gone(&self) -> bool {
        false
    }
    /// Why the core stopped for good, in words for the player, once it has.
    fn gone_reason(&self) -> Option<String> {
        None
    }
    /// A call to the `Sidecar` running beside the core in its host process, and its answer;
    /// None for a core in slot's own, or a host gone.
    fn sidecar(&mut self, _msg: &[u8]) -> Option<Vec<u8>> {
        None
    }
}

/// What runs beside a core in its host process, where the core's memory is (see remote's
/// `serve`): slot's `RetroCore::sidecar` calls reach it with the core at hand.
pub trait Sidecar {
    fn call(&mut self, core: &mut dyn RetroCore, msg: &[u8]) -> Vec<u8>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Recorder(Vec<ButtonMask>);

    impl RetroCore for Recorder {
        fn load(&mut self, _rom: &Path) -> Result<(), CoreError> {
            Ok(())
        }
        fn run_frame(&mut self, input: ButtonMask) {
            self.0.push(input);
        }
        fn video_xrgb8888(&self) -> &[u8] {
            &[]
        }
        fn take_audio(&mut self) -> Vec<i16> {
            Vec::new()
        }
        fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
            Ok(Vec::new())
        }
        fn unserialize(&mut self, _data: &[u8]) -> Result<(), CoreError> {
            Ok(())
        }
        fn save_ram(&self) -> Option<Vec<u8>> {
            None
        }
        fn load_save_ram(&mut self, _data: &[u8]) -> Result<(), CoreError> {
            Ok(())
        }
        fn av_info(&self) -> AvInfo {
            AvInfo {
                fps: 60.0,
                sample_rate: 48_000.0,
            }
        }
    }

    #[test]
    fn a_core_without_link_mode_runs_player_1_alone() {
        let mut core = Recorder::default();
        core.run_frame_linked(ButtonMask(ButtonMask::A), ButtonMask(ButtonMask::B));
        assert_eq!(core.0, vec![ButtonMask(ButtonMask::A)]);
    }
}
