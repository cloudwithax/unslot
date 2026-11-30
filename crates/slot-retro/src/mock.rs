use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::core::{AvInfo, ButtonMask, CoreError, RetroCore, GBA_H, GBA_W};

const FPS: f64 = 59.7275;
const SAMPLE_RATE: f64 = 32768.0;
const TONE_HZ: f64 = 440.0;
const AMPLITUDE: f64 = 6000.0;
const SRAM_LEN: usize = 8 * 1024;

fn samples_at(frame: u64) -> u64 {
    (frame as f64 * SAMPLE_RATE / FPS) as u64
}

pub struct MockCore {
    frame: u64,
    video: Vec<u8>,
    audio: Vec<i16>,
    sram: Option<Vec<u8>>,
    skip_next: bool,
    /// The machine's memory, as a real core exposes it to a netplay desync check: the frame
    /// number and the two pads are written into it, so a pair of these agree exactly while they
    /// are stepped over the same frames with the same buttons.
    ram: Vec<u8>,
    /// What this core calls itself and its version.
    id: (String, String),
    /// A test's say in whether this machine steps on alone, or stays out of step for good.
    drift: Option<Arc<AtomicBool>>,
    spoil: Option<Arc<AtomicBool>>,
}

/// Where `spoil` leaves its mark, out of the way of the frame number and the pads.
const RAM_SPOIL: usize = 1024;
/// Where the frame number and the two pads are written in `ram`.
const RAM_FRAME: usize = 0;
const RAM_PADS: usize = 8;
const RAM_LEN: usize = 8 * 1024;

impl Default for MockCore {
    fn default() -> Self {
        Self::new()
    }
}

impl MockCore {
    pub fn new() -> Self {
        let mut c = MockCore {
            frame: 0,
            video: vec![0; (GBA_W * GBA_H * 4) as usize],
            audio: Vec::new(),
            sram: None,
            skip_next: false,
            ram: vec![0; RAM_LEN],
            id: (String::new(), String::new()),
            drift: None,
            spoil: None,
        };
        c.render();
        c
    }

    /// Gives this core the name and version a real one reports for itself.
    pub fn named(mut self, name: &str, version: &str) -> Self {
        self.id = (name.to_string(), version.to_string());
        self
    }

    /// Makes this machine step on alone while the flag is set, once, as a core that steps off
    /// something other than the two pads does. Its memory no longer matches its peer's, and a
    /// state of the peer's puts it right — which is what a netplay resync is for.
    pub fn drifting(mut self, drift: Arc<AtomicBool>) -> Self {
        self.drift = Some(drift);
        self
    }

    /// Leaves a mark in this machine's memory while the flag is set, which no state of its
    /// peer's can take out, as two devices on different dumps of one game are.
    pub fn spoiling(mut self, spoil: Arc<AtomicBool>) -> Self {
        self.spoil = Some(spoil);
        self
    }

    fn sync_ram(&mut self) {
        let frame = self.frame.to_le_bytes();
        self.ram[RAM_FRAME..RAM_FRAME + 8].copy_from_slice(&frame);
    }

    fn render(&mut self) {
        let t = self.frame as u32;
        let mut i = 0;
        for y in 0..GBA_H {
            let g = (y * 255 / (GBA_H - 1)) as u8;
            for x in 0..GBA_W {
                let r = x.wrapping_add(t) as u8;
                let b = if (x.wrapping_add(y).wrapping_add(t) / 8) % 2 == 0 {
                    0
                } else {
                    255
                };
                self.video[i] = b;
                self.video[i + 1] = g;
                self.video[i + 2] = r;
                self.video[i + 3] = 0;
                i += 4;
            }
        }
    }
}

impl RetroCore for MockCore {
    fn load(&mut self, _rom: &Path) -> Result<(), CoreError> {
        self.frame = 0;
        self.audio.clear();
        self.sram = Some(vec![0; SRAM_LEN]);
        self.ram = vec![0; RAM_LEN];
        self.sync_ram();
        self.render();
        Ok(())
    }

    fn run_frame(&mut self, _input: ButtonMask) {
        let start = samples_at(self.frame);
        self.frame += 1;
        self.sync_ram();
        let end = samples_at(self.frame);
        self.audio.reserve(((end - start) * 2) as usize);
        for n in start..end {
            let v = (std::f64::consts::TAU * TONE_HZ * n as f64 / SAMPLE_RATE).sin() * AMPLITUDE;
            let s = v as i16;
            self.audio.push(s);
            self.audio.push(s);
        }
        if !self.skip_next {
            self.render();
        }
    }

    fn set_frame_skip(&mut self, skip: bool) {
        self.skip_next = skip;
    }

    fn video_xrgb8888(&self) -> &[u8] {
        &self.video
    }

    fn take_audio(&mut self) -> Vec<i16> {
        std::mem::take(&mut self.audio)
    }

    fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
        Ok(self.frame.to_le_bytes().to_vec())
    }

    fn state_size(&mut self) -> Option<usize> {
        Some(8)
    }

    fn serialize_to(&mut self, buf: &mut [u8]) -> Result<(), CoreError> {
        buf.copy_from_slice(&self.frame.to_le_bytes());
        Ok(())
    }

    fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
        let bytes: [u8; 8] = data
            .try_into()
            .map_err(|_| CoreError::State(format!("expected 8 bytes, got {}", data.len())))?;
        self.frame = u64::from_le_bytes(bytes);
        self.sync_ram();
        self.audio.clear();
        self.render();
        Ok(())
    }

    /// Steps one frame of a two-pad session, both pads landing in the machine's memory so a
    /// pair of these that were handed the same pair of masks agree, and one handed the two the
    /// wrong way round does not.
    fn run_frame_linked(&mut self, p1: ButtonMask, p2: ButtonMask) {
        self.run_frame(p1);
        self.ram[RAM_PADS..RAM_PADS + 2].copy_from_slice(&p1.0.to_le_bytes());
        self.ram[RAM_PADS + 2..RAM_PADS + 4].copy_from_slice(&p2.0.to_le_bytes());
        if self
            .drift
            .as_ref()
            .is_some_and(|d| d.swap(false, Ordering::SeqCst))
        {
            self.frame += 1000;
            self.sync_ram();
        }
        if self
            .spoil
            .as_ref()
            .is_some_and(|s| s.load(Ordering::SeqCst))
        {
            self.ram[RAM_SPOIL] = 0xff;
        }
    }

    fn core_id(&self) -> (String, String) {
        self.id.clone()
    }

    fn memory_region(&mut self, id: u32) -> Option<(*mut u8, usize)> {
        let len = self.ram.len();
        (id == crate::ffi::MEMORY_SYSTEM_RAM).then_some((self.ram.as_mut_ptr(), len))
    }

    fn save_ram(&self) -> Option<Vec<u8>> {
        self.sram.clone()
    }

    fn load_save_ram(&mut self, data: &[u8]) -> Result<(), CoreError> {
        match &mut self.sram {
            Some(s) if s.len() == data.len() => {
                s.copy_from_slice(data);
                Ok(())
            }
            Some(s) => Err(CoreError::State(format!(
                "save ram is {} bytes, got {}",
                s.len(),
                data.len()
            ))),
            None => Err(CoreError::State("no rom loaded".into())),
        }
    }

    fn av_info(&self) -> AvInfo {
        AvInfo {
            fps: FPS,
            sample_rate: SAMPLE_RATE,
        }
    }
}
