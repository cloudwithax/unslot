use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use slot_ftrace::{self as ft, ev};

use crate::cable::{self, Cable};
use crate::cheevos::{Start, Tracker};
use slot_retro::{
    AvInfo, ButtonMask, CoreError, CoreOption, Link, LinkChannel, RetroCore, Rumble, Sticks, GBA_H,
    GBA_W, NETPACKET_RELIABLE,
};
use slot_store::RUN_AHEAD_MAX;

use crate::audio::Ring;
use crate::drc::{drc_target, Level};
use crate::frames::{FrameRef, Frames, Picture, Shape, SharedPicture};
use crate::link_state;
use crate::persist::Snapshot;
use crate::resample::Resampler;
use crate::rewind::{RewindThread, REWIND_BYTES};
use slot_gfx::SharedGame;

const PRESENT: Duration = Duration::from_nanos(16_666_667);

/// Fast-forward speeds are in quarters of a frame a present, so 6 runs at 1.5x.
pub const FAST_QUARTERS: u32 = 24;

pub const FAST_QUARTERS_MAX: u32 = 24;

const FAST_TARGET: Duration = Duration::from_micros(14_000);

const COST_BLEND: u32 = 4;

const SNAPSHOT_EVERY: u32 = 2;

const STALL: Duration = Duration::from_millis(25);

/// How long the emu thread may stay in one round of its loop before its core is taken to have
/// hung: longer than any core call slot waits out itself, a standalone emulator's 20 s save.
/// Retro8 never comes back from 4 Giga Boss Fights' first frame, and slot waited on it for good.
const WEDGED_MS: u64 = if cfg!(test) { 300 } else { 30_000 };

/// How often a wait on the emu thread looks to see whether its core has hung.
const REPLY_POLL: Duration = Duration::from_millis(100);

/// A hung core was left running on its thread. Nothing frees it or the core's library short of
/// slot starting again, and an in-process core cannot open beside it.
static ABANDONED: AtomicBool = AtomicBool::new(false);

/// Whether a hung core has been left running, for slot to start again once its cart is out.
pub fn abandoned() -> bool {
    ABANDONED.load(Ordering::Relaxed)
}

const RATE_WINDOW: u32 = 300;

const TRACE_EVERY: u64 = 300;

const MAX_LINK_PACKETS_PER_PRESENT: u32 = 256;

/// Whether the frontend can draw a frame left in a buffer the core's own process shares, in
/// `Shared::drawable`. It has not said so yet: the frames come out copied as well as shared,
/// which costs a frame's copy rather than a frame lost to asking.
const DRAWABLE_UNKNOWN: u8 = 0;
/// It draws them where they are: the emu thread copies nothing out.
const DRAWABLE_YES: u8 = 1;
/// It cannot: the emu thread copies every frame out, as it always did.
const DRAWABLE_NO: u8 = 2;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Speed {
    Paused,
    Normal,
    Fast,
}

impl Speed {
    fn from_u8(v: u8) -> Speed {
        match v {
            0 => Speed::Paused,
            1 => Speed::Normal,
            _ => Speed::Fast,
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum CoreState {
    Loading,
    Ready,
    Failed,
}

/// How a two-player session runs the core, told the emu thread when the other device arrives.
/// Which one it is comes from the game and the core it is seated on (see `App::link_play`).
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum LinkPlay {
    /// The core's own link, over libretro's netpacket interface: the two machines talk to each
    /// other through the core itself, which the GBA's cores do, and slot only carries their
    /// packets.
    CoreLink,
    /// The core runs both machines itself, as mGBA's patched link mode does: both ends run the
    /// pair and nothing about the machine crosses the wire but its state once, and the two Game
    /// Boy Advances' BIOS files are checked then.
    Paired { player: u8 },
    /// Two copies of the core stepped together, one pad each: the host runs port 0 and sends its
    /// machine to the joiner, which runs port 1 and carries on from it. Both ends' memory is
    /// checked against the other's as they go, and the host sends it again when they part.
    Lockstep { player: u8 },
}

impl LinkPlay {
    /// Which player this end is: the host is 1, on port 0; the joiner is 2, on port 1.
    pub fn player(self) -> u8 {
        match self {
            LinkPlay::CoreLink => 0,
            LinkPlay::Paired { player } | LinkPlay::Lockstep { player } => player,
        }
    }
}

pub struct EmuHandle {
    frames: Arc<Frames>,
    shared: Arc<Shared>,
    cmds: Sender<Cmd>,
    join: Option<JoinHandle<()>>,
    rumble: Rumble,
    link: Link,
}

enum Cmd {
    Load(Vec<u8>),
    Save(Sender<Vec<u8>>),
    Sav(Sender<Option<Vec<u8>>>),
    Thumb(Sender<Option<Vec<u8>>>),
    BeginLink(u16, Box<dyn LinkChannel>),
    EndLink,
    BeginCable(LinkPlay, Box<dyn LinkChannel>),
    SetOption(String, String),
    Options(Sender<Vec<CoreOption>>),
    SetDisk(u32),
    Refresh,
    Cheevos(Start),
    Softcore,
    PauseWait(Sender<u32>),
    Cheats(Vec<(bool, String)>),
}

impl Cmd {
    /// Which command this is, for the trace.
    fn kind(&self) -> i64 {
        match self {
            Cmd::Load(_) => 0,
            Cmd::Save(_) => 1,
            Cmd::Sav(_) => 2,
            Cmd::Thumb(_) => 3,
            Cmd::BeginLink(..) => 4,
            Cmd::EndLink => 5,
            Cmd::BeginCable(..) => 6,
            Cmd::SetOption(..) => 7,
            Cmd::Options(_) => 8,
            Cmd::SetDisk(_) => 9,
            Cmd::Refresh => 10,
            Cmd::Cheevos(_) => 11,
            Cmd::Softcore => 12,
            Cmd::PauseWait(_) => 13,
            Cmd::Cheats(_) => 14,
        }
    }
}

struct Shared {
    input: AtomicU16,
    /// Buttons pressed since the last frame ran, so a quick tap between two frames (e.g. on a
    /// 30 FPS core) is still seen for at least one frame instead of vanishing before it is polled.
    input_latched: AtomicU16,
    sticks: AtomicU64,
    /// The core's disc count in the high half and the disc in the drive in the low.
    disks: AtomicU64,
    speed: AtomicU8,
    observed: AtomicU8,
    state: AtomicU8,
    rewind: AtomicBool,
    rewind_fill: AtomicU8,
    turbo: AtomicBool,
    recording: AtomicBool,
    stop: AtomicBool,
    volume: AtomicU8,
    fast_quarters: AtomicU32,
    ff_sound: AtomicBool,
    runahead: AtomicU8,
    published: AtomicU64,
    /// Whether the frontend draws frames left in the core's own buffers where they are.
    drawable: AtomicU8,
    /// The set of those buffers the frontend has images of, which it needs the fds of when it
    /// does not: the emu thread sends them along until it agrees.
    have_generation: AtomicU64,
    resume_refused: AtomicBool,
    sav_refused: AtomicBool,
    /// When the emu thread last came round its loop, in `boot_time` ms.
    beat: AtomicU64,
    /// The core's hang has been said in the log.
    wedged: AtomicBool,
    link_lost: AtomicBool,
    linked: AtomicU64,
    peer_ended: AtomicBool,
    bios_mismatch: AtomicBool,
    /// Why a netplay session was refused or gave up, as `cable::Reject::code`, or 0.
    netplay_fail: AtomicU8,
    /// How many times a drifted pair has been put back together.
    netplay_resyncs: AtomicU32,
    driven: AtomicBool,
    locked: AtomicBool,
    present_ns: AtomicU64,
    /// How many frames the core has run, for the FPS counter to count the rate from.
    frames_run: AtomicU64,
    /// The rate the core wants to run at, in thousandths of a frame a second.
    core_fps_milli: AtomicU32,
    requested: AtomicBool,
    /// What the game's achievements have said, for the frontend to show.
    cheevos: Mutex<Vec<slot_cheevos::Notice>>,
    /// Why the core failed, in words for the player.
    failure: Mutex<Option<String>>,
    clock: Mutex<Clock>,
    clocked: Condvar,
}

#[derive(Default)]
struct Clock {
    tick: u64,
    done: u64,
}

impl Shared {
    fn fail(&self, why: String) {
        if let Ok(mut failure) = self.failure.lock() {
            failure.get_or_insert(why);
        }
        self.state.store(CoreState::Failed as u8, Ordering::Release);
    }

    fn beat(&self) {
        self.beat
            .store(crate::boot_time::ms() as u64, Ordering::Relaxed);
    }

    /// Whether the running core has kept the emu thread in one call for over `WEDGED_MS`.
    fn wedged(&self) -> bool {
        if self.state.load(Ordering::Acquire) != CoreState::Ready as u8 {
            return false;
        }
        let since = self.beat.load(Ordering::Relaxed);
        let wedged = (crate::boot_time::ms() as u64).saturating_sub(since) > WEDGED_MS;
        if wedged && !self.wedged.swap(true, Ordering::Relaxed) {
            eprintln!(
                "slot: emu: the core has not come back from a call in {} s, leaving it",
                WEDGED_MS / 1000
            );
        }
        wedged
    }

    /// The emu thread's answer, or None once it is gone or its core has hung.
    fn reply<T>(&self, rx: &Receiver<T>) -> Option<T> {
        loop {
            match rx.recv_timeout(REPLY_POLL) {
                Ok(v) => return Some(v),
                Err(RecvTimeoutError::Timeout) if !self.wedged() => {}
                Err(_) => return None,
            }
        }
    }
}

impl EmuHandle {
    pub fn spawn(
        core: Box<dyn RetroCore>,
        rom: PathBuf,
        ring: Arc<Ring>,
        sav: Option<Vec<u8>>,
        resume: Option<Vec<u8>>,
    ) -> Self {
        Self::spawn_as(core, rom, ring, sav, resume, None)
    }

    pub fn spawn_linked(
        core: Box<dyn RetroCore>,
        rom: PathBuf,
        ring: Arc<Ring>,
        sav: Option<Vec<u8>>,
        resume: Option<Vec<u8>>,
        player: u8,
    ) -> Self {
        Self::spawn_as(core, rom, ring, sav, resume, Some(player))
    }

    fn spawn_as(
        core: Box<dyn RetroCore>,
        rom: PathBuf,
        ring: Arc<Ring>,
        sav: Option<Vec<u8>>,
        resume: Option<Vec<u8>>,
        player: Option<u8>,
    ) -> Self {
        let rumble = core.rumble();
        let link = core.net();
        let frames = Frames::new((GBA_W * GBA_H * 4) as usize);
        let shared = Arc::new(Shared {
            input: AtomicU16::new(0),
            input_latched: AtomicU16::new(0),
            sticks: AtomicU64::new(0),
            disks: AtomicU64::new(0),
            speed: AtomicU8::new(Speed::Paused as u8),
            observed: AtomicU8::new(Speed::Paused as u8),
            state: AtomicU8::new(CoreState::Loading as u8),
            rewind: AtomicBool::new(false),
            rewind_fill: AtomicU8::new(0),
            turbo: AtomicBool::new(true),
            recording: AtomicBool::new(true),
            stop: AtomicBool::new(false),
            volume: AtomicU8::new(100),
            fast_quarters: AtomicU32::new(FAST_QUARTERS),
            ff_sound: AtomicBool::new(false),
            runahead: AtomicU8::new(0),
            published: AtomicU64::new(0),
            drawable: AtomicU8::new(DRAWABLE_UNKNOWN),
            have_generation: AtomicU64::new(0),
            resume_refused: AtomicBool::new(false),
            sav_refused: AtomicBool::new(false),
            beat: AtomicU64::new(0),
            wedged: AtomicBool::new(false),
            link_lost: AtomicBool::new(false),
            linked: AtomicU64::new(0),
            peer_ended: AtomicBool::new(false),
            bios_mismatch: AtomicBool::new(false),
            frames_run: AtomicU64::new(0),
            core_fps_milli: AtomicU32::new(0),
            netplay_fail: AtomicU8::new(0),
            netplay_resyncs: AtomicU32::new(0),
            driven: AtomicBool::new(false),
            locked: AtomicBool::new(false),
            present_ns: AtomicU64::new(PRESENT.as_nanos() as u64),
            requested: AtomicBool::new(false),
            cheevos: Mutex::new(Vec::new()),
            failure: Mutex::new(None),
            clock: Mutex::new(Clock::default()),
            clocked: Condvar::new(),
        });
        let (tx, rx) = channel();
        let worker = Worker {
            frames: frames.clone(),
            shared: shared.clone(),
            cmds: rx,
            player,
        };
        let worker_link = link.clone();
        let join = std::thread::Builder::new()
            .name("slot-emu".into())
            .spawn(move || worker.run(core, rom, ring, sav, resume, worker_link))
            .ok();
        if join.is_none() {
            shared.fail("The emulator could not be started".into());
        }
        EmuHandle {
            frames,
            shared,
            cmds: tx,
            join,
            rumble,
            link,
        }
    }

    pub fn rumble(&self) -> &Rumble {
        &self.rumble
    }

    pub fn net(&self) -> &Link {
        &self.link
    }

    pub fn linked_frames(&self) -> u64 {
        self.shared.linked.load(Ordering::Relaxed)
    }

    pub fn link_lost(&self) -> bool {
        self.shared.link_lost.load(Ordering::Relaxed)
    }

    pub fn peer_ended(&self) -> bool {
        self.shared.peer_ended.load(Ordering::Relaxed)
    }

    /// How many frames the core has run so far.
    pub fn frames_run(&self) -> u64 {
        self.shared.frames_run.load(Ordering::Relaxed)
    }

    /// The frames a second the core is meant to run at, or 0 before it says.
    pub fn core_fps(&self) -> f64 {
        f64::from(self.shared.core_fps_milli.load(Ordering::Relaxed)) / 1000.0
    }

    pub fn bios_mismatch(&self) -> bool {
        self.shared.bios_mismatch.load(Ordering::Relaxed)
    }

    /// Why the netplay session this end was in was refused or given up, if it was.
    pub fn netplay_fail(&self) -> Option<cable::Reject> {
        match self.shared.netplay_fail.load(Ordering::Relaxed) {
            0 => None,
            code => Some(cable::Reject::from_code(code)),
        }
    }

    /// How many times a drifted pair has been put back together this session.
    pub fn netplay_resyncs(&self) -> u32 {
        self.shared.netplay_resyncs.load(Ordering::Relaxed)
    }

    pub fn begin_link(&self, client_id: u16, transport: Box<dyn LinkChannel>) {
        request(
            &self.cmds,
            &self.shared,
            Cmd::BeginLink(client_id, transport),
        );
    }

    pub fn begin_cable(&self, play: LinkPlay, transport: Box<dyn LinkChannel>) {
        request(&self.cmds, &self.shared, Cmd::BeginCable(play, transport));
    }

    /// Follows the game's achievements from now on.
    pub fn start_cheevos(&self, start: Start) {
        let _ = self.cmds.send(Cmd::Cheevos(start));
    }

    /// Hardcore off for the rest of the game.
    pub fn cheevos_softcore(&self) {
        let _ = self.cmds.send(Cmd::Softcore);
    }

    /// What the game's achievements have said since last asked.
    pub fn take_cheevos(&self) -> Vec<slot_cheevos::Notice> {
        std::mem::take(
            &mut *self
                .shared
                .cheevos
                .lock()
                .unwrap_or_else(|e| e.into_inner()),
        )
    }

    pub fn end_link(&self) {
        request(&self.cmds, &self.shared, Cmd::EndLink);
    }

    pub fn set_option(&self, key: &str, value: &str) {
        request(
            &self.cmds,
            &self.shared,
            Cmd::SetOption(key.to_owned(), value.to_owned()),
        );
    }

    /// Gives the core the game's cheats, each as whether it is on and its code, in place of
    /// any it had.
    pub fn set_cheats(&self, cheats: Vec<(bool, String)>) {
        request(&self.cmds, &self.shared, Cmd::Cheats(cheats));
    }

    pub fn request_options(&self) -> Receiver<Vec<CoreOption>> {
        let (tx, rx) = channel();
        request(&self.cmds, &self.shared, Cmd::Options(tx));
        rx
    }

    pub fn set_driven(&self, driven: bool) {
        self.shared.driven.store(driven, Ordering::Relaxed);
        self.shared.clocked.notify_all();
    }

    pub fn locked(&self) -> bool {
        self.shared.locked.load(Ordering::Acquire)
    }

    pub fn tick(&self, present: Duration) {
        self.shared
            .present_ns
            .store(present.as_nanos() as u64, Ordering::Relaxed);
        let mut clock = self.shared.clock.lock().unwrap_or_else(|e| e.into_inner());
        clock.tick += 1;
        ft::instant(ev::TICK, clock.tick as i64);
        ft::counter(ev::TICK_PRESENT_NS, present.as_nanos() as i64);
        self.shared.clocked.notify_all();
    }

    pub fn wait_frame(&self, timeout: Duration) -> bool {
        let until = Instant::now() + timeout;
        let mut clock = self.shared.clock.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if !self.locked() {
                return false;
            }
            if clock.done >= clock.tick {
                return true;
            }
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                return false;
            };
            clock = match self.shared.clocked.wait_timeout(clock, left) {
                Ok((c, _)) => c,
                Err(e) => e.into_inner().0,
            };
        }
    }

    pub fn set_input(&self, mask: ButtonMask) {
        let before = self.shared.input.swap(mask.0, Ordering::Relaxed);
        let rising = mask.0 & !before;
        if rising != 0 {
            self.shared
                .input_latched
                .fetch_or(rising, Ordering::Relaxed);
        }
        crate::latency::applied(before, mask.0);
    }

    pub fn input(&self) -> ButtonMask {
        ButtonMask(self.shared.input.load(Ordering::Relaxed))
    }

    pub fn disk_count(&self) -> u32 {
        (self.shared.disks.load(Ordering::Relaxed) >> 32) as u32
    }

    pub fn disk_index(&self) -> u32 {
        self.shared.disks.load(Ordering::Relaxed) as u32
    }

    /// Swaps the disc in the drive, as the console's tray would.
    pub fn set_disk(&self, index: u32) {
        let _ = self.cmds.send(Cmd::SetDisk(index));
    }

    pub fn set_sticks(&self, sticks: Sticks) {
        self.shared
            .sticks
            .store(pack_sticks(sticks), Ordering::Relaxed);
    }

    pub fn latest_frame(&self) -> Option<FrameRef> {
        self.frames.latest()
    }

    /// What the frontend made of a picture left in a buffer the core's own process shares: drawn
    /// where it was, or not, and which set of buffers it now has images of. Until it says it can
    /// draw them, the emu thread copies the picture out as well, so none is lost to learning it.
    pub fn picture_drawn(&self, generation: u64, outcome: SharedGame) {
        match outcome {
            SharedGame::Drawn => {
                self.shared
                    .have_generation
                    .store(generation, Ordering::Relaxed);
                self.shared.drawable.store(DRAWABLE_YES, Ordering::Relaxed);
            }
            SharedGame::NeedFds => {
                // No images of that set here: the fds of it are wanted with the next picture.
                self.shared.have_generation.store(0, Ordering::Relaxed);
            }
            SharedGame::Unsupported => {
                self.shared.drawable.store(DRAWABLE_NO, Ordering::Relaxed);
            }
        }
    }

    pub fn set_speed(&self, speed: Speed) {
        self.shared.speed.store(speed as u8, Ordering::Relaxed);
    }

    pub fn has_published(&self) -> bool {
        self.shared.published.load(Ordering::Relaxed) > 0
    }

    pub fn frame_ready(&self) -> bool {
        self.frames.is_ready()
    }

    pub fn frames_taken(&self) -> u64 {
        self.frames.taken()
    }

    pub fn published_count(&self) -> u64 {
        self.shared.published.load(Ordering::Relaxed)
    }

    pub fn observed_speed(&self) -> Speed {
        Speed::from_u8(self.shared.observed.load(Ordering::Acquire))
    }

    /// Never writes the core's save ram back: the card's save could not be read, and a blank
    /// one written over it would lose it.
    pub fn refuse_save_ram(&self) {
        self.shared.sav_refused.store(true, Ordering::Release);
    }

    pub fn set_volume(&self, level: u8) {
        self.shared.volume.store(level.min(100), Ordering::Relaxed);
    }

    pub fn set_fast_quarters(&self, quarters: u32) {
        self.shared
            .fast_quarters
            .store(quarters.clamp(4, FAST_QUARTERS_MAX), Ordering::Relaxed);
    }

    pub fn fast_quarters(&self) -> u32 {
        self.shared.fast_quarters.load(Ordering::Relaxed)
    }

    pub fn set_ff_sound(&self, on: bool) {
        self.shared.ff_sound.store(on, Ordering::Relaxed);
    }

    pub fn ff_sound(&self) -> bool {
        self.shared.ff_sound.load(Ordering::Relaxed)
    }

    pub fn set_runahead(&self, frames: u8) {
        self.shared
            .runahead
            .store(frames.min(RUN_AHEAD_MAX), Ordering::Relaxed);
    }

    pub fn runahead(&self) -> u8 {
        self.shared.runahead.load(Ordering::Relaxed)
    }

    pub fn set_rewinding(&self, on: bool) {
        self.shared.rewind.store(on, Ordering::Relaxed);
    }

    pub fn set_turbo(&self, on: bool) {
        self.shared.turbo.store(on, Ordering::Relaxed);
    }

    pub fn set_rewind_recording(&self, on: bool) {
        self.shared.recording.store(on, Ordering::Relaxed);
    }

    pub fn rewind_fill(&self) -> u8 {
        self.shared.rewind_fill.load(Ordering::Relaxed)
    }

    /// Why the core failed, in words for the player, once it has.
    pub fn failure(&self) -> Option<String> {
        if self.shared.wedged() {
            return Some("The core froze and stopped responding".into());
        }
        self.shared.failure.lock().ok().and_then(|f| f.clone())
    }

    pub fn state(&self) -> CoreState {
        match self.shared.state.load(Ordering::Acquire) {
            0 => CoreState::Loading,
            1 if self.shared.wedged() => CoreState::Failed,
            1 => CoreState::Ready,
            _ => CoreState::Failed,
        }
    }

    pub fn request_state(&self) -> Receiver<Vec<u8>> {
        let (tx, rx) = channel();
        request(&self.cmds, &self.shared, Cmd::Save(tx));
        rx
    }

    pub fn refresh(&self) {
        request(&self.cmds, &self.shared, Cmd::Refresh);
    }

    pub fn request_load(&self, state: Vec<u8>) {
        request(&self.cmds, &self.shared, Cmd::Load(state));
    }

    pub fn snapshot(&self) -> EmuSnapshot {
        EmuSnapshot {
            cmds: self.cmds.clone(),
            shared: self.shared.clone(),
        }
    }
}

#[derive(Clone)]
pub struct EmuSnapshot {
    cmds: Sender<Cmd>,
    shared: Arc<Shared>,
}

impl Snapshot for EmuSnapshot {
    fn state(&self) -> Option<Vec<u8>> {
        let (tx, rx) = channel();
        request(&self.cmds, &self.shared, Cmd::Save(tx)).then_some(())?;
        self.shared.reply(&rx)
    }

    fn save_ram(&self) -> Option<Vec<u8>> {
        let (tx, rx) = channel();
        request(&self.cmds, &self.shared, Cmd::Sav(tx)).then_some(())?;
        self.shared.reply(&rx).flatten()
    }

    fn thumb(&self) -> Option<Vec<u8>> {
        let (tx, rx) = channel();
        request(&self.cmds, &self.shared, Cmd::Thumb(tx)).then_some(())?;
        self.shared.reply(&rx).flatten()
    }

    fn load(&self, state: Vec<u8>) {
        request(&self.cmds, &self.shared, Cmd::Load(state));
    }

    fn resume_trusted(&self) -> bool {
        !self.shared.resume_refused.load(Ordering::Acquire)
    }

    fn save_ram_trusted(&self) -> bool {
        !self.shared.sav_refused.load(Ordering::Acquire)
    }

    fn pause_wait(&self) -> u32 {
        let (tx, rx) = channel();
        if !request(&self.cmds, &self.shared, Cmd::PauseWait(tx)) {
            return 0;
        }
        self.shared.reply(&rx).unwrap_or(0)
    }
}

fn request(cmds: &Sender<Cmd>, shared: &Shared, cmd: Cmd) -> bool {
    if cmds.send(cmd).is_err() {
        return false;
    }
    shared.requested.store(true, Ordering::Release);
    let _clock = shared.clock.lock().unwrap_or_else(|e| e.into_inner());
    shared.clocked.notify_all();
    true
}

enum Wait {
    Tick(u64),
    Request,
    Late,
}

impl Drop for EmuHandle {
    fn drop(&mut self) {
        eprintln!("slot: emu: stopping at {:.1} ms", crate::boot_time::ms());
        self.shared.stop.store(true, Ordering::Relaxed);
        if self.shared.wedged() {
            // Its thread never comes back to be joined: it is left as it is.
            ABANDONED.store(true, Ordering::Relaxed);
            return;
        }
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        eprintln!("slot: emu: stopped at {:.1} ms", crate::boot_time::ms());
    }
}

struct Worker {
    frames: Arc<Frames>,
    shared: Arc<Shared>,
    cmds: Receiver<Cmd>,
    player: Option<u8>,
}

impl Worker {
    fn for_core(&self, state: Vec<u8>) -> Vec<u8> {
        match self.player {
            Some(_) if !link_state::is_pair(&state) => link_state::pair(&state),
            _ => state,
        }
    }

    fn for_card(&self, state: Vec<u8>) -> Vec<u8> {
        self.player
            .and_then(|p| link_state::local(&state, p))
            .unwrap_or(state)
    }

    fn run(
        self,
        mut core: Box<dyn RetroCore>,
        rom: PathBuf,
        ring: Arc<Ring>,
        sav: Option<Vec<u8>>,
        resume: Option<Vec<u8>>,
        link: Link,
    ) {
        eprintln!(
            "slot: emu: loading {} at {:.1} ms",
            rom.display(),
            crate::boot_time::ms()
        );
        let preloaded_resume = resume
            .as_ref()
            .is_some_and(|r| core.preload_resume(&self.for_core(r.clone())));
        if let Err(e) = core.load(&rom) {
            eprintln!("slot: {e}");
            self.shared.fail(match e {
                // A core host that died while loading fails the load with an io error.
                _ if core.gone() => core
                    .gone_reason()
                    .unwrap_or_else(|| "The core crashed".into()),
                slot_retro::CoreError::Io(e) => format!("The game file could not be read: {e}"),
                _ => "The core refused this game. The file may be damaged, the wrong format, \
                      or need a BIOS."
                    .into(),
            });
            return;
        }
        if let Some(sav) = sav {
            eprintln!(
                "slot: emu: save ram, {} bytes, at {:.1} ms",
                sav.len(),
                crate::boot_time::ms()
            );
            if let Err(e) = core.load_save_ram(&sav) {
                eprintln!("slot: save ram: {e}");
                self.shared.sav_refused.store(true, Ordering::Release);
            }
        }
        if preloaded_resume {
            if let Some(resume) = &resume {
                eprintln!(
                    "slot: emu: resume state preloaded ({} bytes) at {:.1} ms",
                    resume.len(),
                    crate::boot_time::ms()
                );
            }
        } else if let Some(resume) = resume {
            eprintln!(
                "slot: emu: resume state, {} bytes, at {:.1} ms",
                resume.len(),
                crate::boot_time::ms()
            );
            let resume = self.for_core(resume);
            // Flycast Xtreme takes a state only once its emulation thread runs, which its first
            // frame starts, so a refusal gets one more try after a frame.
            let taken = core.unserialize(&resume).or_else(|_| {
                core.run_frame(ButtonMask(0));
                core.unserialize(&resume)
            });
            if let Err(e) = taken {
                eprintln!("slot: resume: {e}");
                self.shared.resume_refused.store(true, Ordering::Release);
            }
        }
        let mut av = core.av_info();
        let device_hz = match ring.sample_rate() {
            0 => av.sample_rate,
            hz => hz as f64,
        };
        let mut period = frame_period(av.fps);
        self.shared
            .core_fps_milli
            .store((av.fps * 1000.0).round() as u32, Ordering::Relaxed);
        let mut resampler = Resampler::new(core_hz(av, period), device_hz);
        ring.clear_faults();
        self.shared.beat();
        self.shared
            .state
            .store(CoreState::Ready as u8, Ordering::Release);
        eprintln!("slot: emu: ready at {:.1} ms", crate::boot_time::ms());

        let mut out = Vec::new();
        let mut gated: Option<(bool, bool)> = None;
        let mut was_normal = false;
        let rewind = RewindThread::spawn(REWIND_BYTES);
        let mut since_snapshot = 0;
        let mut cost = FrameCost::seed();
        let mut post_cost = PRESENT - FAST_TARGET;
        let mut fast_span: Option<(Instant, Duration)> = None;
        let mut deadline = Instant::now();
        let mut served = 0u64;
        let mut ticked = false;
        let mut paced = 0u64;
        let mut scale = 0.0f64;
        let mut level = Level::new();
        let mut last_audio = Instant::now();
        let mut rate = TickRate::new(Instant::now(), 0);
        let mut stalled = false;
        let mut turbo_frame = 0u32;
        let mut transport: Option<Box<dyn LinkChannel>> = None;
        let mut cable: Option<Cable> = None;
        let mut cable_stats = CableStats::new();
        let mut ff = (0u32, 0u32, Duration::ZERO, Instant::now());
        // Quarter frames owed at fast forward, carried over to the next present.
        let mut owed = 0u32;
        let mut runahead = RunAhead::default();
        let mut tracker: Option<Tracker> = None;
        let mut iteration = 0i64;
        while !self.shared.stop.load(Ordering::Relaxed) {
            self.shared.beat();
            iteration += 1;
            let _iter = ft::span(ev::EMU_ITER, iteration);
            if core.gone() {
                eprintln!("slot: emu: the core is gone");
                self.shared.fail(
                    core.gone_reason()
                        .unwrap_or_else(|| "The core crashed".into()),
                );
                break;
            }
            for cmd in self.cmds.try_iter() {
                let loaded = matches!(cmd, Cmd::Load(_));
                self.command(
                    cmd,
                    core.as_mut(),
                    &mut tracker,
                    &rom,
                    &mut transport,
                    &mut cable,
                    &mut cable_stats,
                    &link,
                );
                if loaded {
                    ring.prime_silence();
                    level.reset();
                    last_audio = Instant::now();
                    deadline = Instant::now();
                }
            }
            if let Some(t) = &mut tracker {
                let _s = ft::span(ev::EMU_TRACKER_TAKE, 0);
                let notices = t.take();
                if !notices.is_empty() {
                    self.shared
                        .cheevos
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .extend(notices);
                }
            }
            self.shared.disks.store(
                u64::from(core.disk_count()) << 32 | u64::from(core.disk_index()),
                Ordering::Relaxed,
            );

            let link_span = ft::span(ev::EMU_LINK, 0);
            if let Some(t) = transport.as_mut() {
                match cable.as_mut() {
                    Some(c) => {
                        while let Some(buf) = t.try_recv() {
                            c.accept(&buf);
                        }
                        match c.take_handshake() {
                            None => {}
                            Some(cable::Handshake::Refused(reject)) => {
                                // Both ends compare the same two handshakes, so both refuse and
                                // both say so: only the first is acted on.
                                self.fail_netplay(t.as_mut(), reject);
                            }
                            Some(cable::Handshake::Agreed) => {
                                // Both ends run the same core on the same game: the host's
                                // machine is the one the joiner carries on from.
                                eprintln!("slot: netplay: agreed, running the same game");
                                if c.player() == 0 {
                                    if send_state(
                                        core.as_mut(),
                                        t.as_mut(),
                                        Some(c.frame()),
                                        "netplay",
                                    ) {
                                        c.prime();
                                    } else {
                                        self.fail_netplay(t.as_mut(), cable::Reject::State);
                                    }
                                }
                            }
                        }
                        match c.take_drift() {
                            None | Some(cable::Drift::Ok) => {}
                            Some(cable::Drift::Resync) => {
                                self.shared.netplay_resyncs.fetch_add(1, Ordering::Relaxed);
                                eprintln!(
                                    "slot: netplay: the two games have drifted apart at frame {}, putting them back together",
                                    c.frame(),
                                );
                                // Only the host initiates the resync state transfer, pausing at
                                // its current frame until the joiner acknowledges restore so both
                                // ends resume in exact lockstep with no double-send.
                                if c.player() == 0 {
                                    let frame = c.frame();
                                    if send_state(core.as_mut(), t.as_mut(), Some(frame), "netplay")
                                    {
                                        c.begin_resync(frame);
                                    } else {
                                        self.fail_netplay(t.as_mut(), cable::Reject::State);
                                    }
                                }
                            }
                            Some(cable::Drift::Lost) => {
                                eprintln!(
                                    "slot: netplay: the two games will not stay together, {} checks apart at frame {}",
                                    cable::MAX_DRIFTS,
                                    c.frame(),
                                );
                                self.fail_netplay(t.as_mut(), cable::Reject::Drift);
                            }
                        }
                        if c.take_resend() && c.player() == 0 && !c.resyncing() {
                            eprintln!("slot: netplay: player 2 asked for the game again");
                            let frame = c.frame();
                            if send_state(core.as_mut(), t.as_mut(), Some(frame), "netplay") {
                                c.begin_resync(frame);
                            } else {
                                self.fail_netplay(t.as_mut(), cable::Reject::State);
                            }
                        }
                        if !c.lockstep_session() || c.agreed() {
                            if let Some((state_frame, state)) = c.take_state_at() {
                                // The pair mGBA runs itself keeps two machines in one state, and
                                // the two have to be on the same GBA BIOS; a lockstep session's
                                // state is the whole machine the peer sent, which the handshake
                                // has already said is the same core on the same game.
                                let bios_ok = c.lockstep_session()
                                    || link_state::same_bios(
                                        &state,
                                        &core.serialize().unwrap_or_default(),
                                    );
                                if !bios_ok {
                                    eprintln!("slot: cable: the host runs another GBA BIOS");
                                    self.shared.bios_mismatch.store(true, Ordering::Relaxed);
                                } else {
                                    match core.unserialize(&state) {
                                        Ok(()) => {
                                            // Loading another device's state invalidates
                                            // RetroAchievements Hardcore and shifts RAM, so drop
                                            // to softcore and re-baseline delta memory.
                                            if let Some(tr) = tracker.as_mut() {
                                                tr.softcore(core.as_mut());
                                                tr.reset(core.as_mut());
                                            }
                                            if c.lockstep_session() && c.primed() {
                                                let target =
                                                    state_frame.unwrap_or_else(|| c.frame());
                                                eprintln!(
                                                    "slot: netplay: restored {} bytes at frame {}, resuming in lockstep",
                                                    state.len(),
                                                    target,
                                                );
                                                c.finish_resync(target);
                                                t.send(
                                                    NETPACKET_RELIABLE,
                                                    &cable::resync_ack_packet(target),
                                                );
                                            } else {
                                                if let Some(target) = state_frame {
                                                    if target > 0 {
                                                        c.finish_resync(target);
                                                    }
                                                }
                                                eprintln!(
                                                    "slot: {}: restored {} bytes at frame {}, running the host's game",
                                                    match c.lockstep_session() {
                                                        true => "netplay",
                                                        false => "cable",
                                                    },
                                                    state.len(),
                                                    c.frame(),
                                                );
                                                c.prime();
                                                t.send(NETPACKET_RELIABLE, &cable::ready_packet());
                                            }
                                        }
                                        Err(e) => {
                                            eprintln!("slot: cable: the state was refused: {e}");
                                            if c.lockstep_session() {
                                                self.fail_netplay(t.as_mut(), cable::Reject::State);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                        if !t.is_closed() && !c.lost() {
                            self.shared.link_lost.store(false, Ordering::Relaxed);
                        }
                    }
                    None => drain_transport(t.as_mut(), &link, MAX_LINK_PACKETS_PER_PRESENT),
                }
                if t.peer_ended() {
                    self.shared.peer_ended.store(true, Ordering::Relaxed);
                }
                if t.is_closed() {
                    self.shared.link_lost.store(true, Ordering::Relaxed);
                }
            }
            core.pump_link();
            flush_outbound(&mut transport, &link);
            drop(link_span);

            let speed = self.speed();
            self.shared.observed.store(speed as u8, Ordering::Release);
            let ff_sound = self.shared.ff_sound.load(Ordering::Relaxed);
            let rewinding = speed != Speed::Paused && self.shared.rewind.load(Ordering::Relaxed);
            let gate = (
                speed == Speed::Fast && !ff_sound,
                speed == Speed::Paused || rewinding,
            );
            if gated != Some(gate) {
                ring.set_muted(gate.0);
                ring.set_idle(gate.1);
                gated = Some(gate);
            }
            let normal = speed == Speed::Normal && !rewinding;
            if normal && !was_normal {
                ring.prime_silence();
                level.reset();
                last_audio = Instant::now();
                deadline = Instant::now();
            }
            was_normal = normal;
            let lock = self.shared.driven.load(Ordering::Relaxed)
                && speed == Speed::Normal
                && !rewinding
                && transport.is_none();
            ft::counter(ev::EMU_SPEED, speed as i64);
            ft::counter(ev::EMU_LOCK, i64::from(lock));
            if lock != self.shared.locked.load(Ordering::Relaxed) {
                self.shared.locked.store(lock, Ordering::Release);
                deadline = Instant::now();
                rate.restart(deadline, self.current_tick());
                self.shared.clocked.notify_all();
            }
            let ahead =
                if speed == Speed::Normal && !rewinding && transport.is_none() && !runahead.refused
                {
                    u32::from(self.shared.runahead.load(Ordering::Relaxed))
                } else {
                    0
                };
            let live_input = self.shared.input.load(Ordering::Relaxed);
            // Cable/lockstep only exchanges digital button masks, never analog sticks:
            // feeding local sticks into port 0 on either device would immediately diverge.
            let sticks = match cable.is_some() {
                true => [0; 4],
                false => unpack_sticks(self.shared.sticks.load(Ordering::Relaxed)),
            };
            core.set_sticks(0, sticks);
            let mut span = 1u32;
            let ceiling = match speed {
                Speed::Paused => 0,
                Speed::Normal if lock && !ticked => 0,
                Speed::Normal => 1,
                Speed::Fast => {
                    owed += self.shared.fast_quarters.load(Ordering::Relaxed);
                    let whole = owed / 4;
                    owed %= 4;
                    whole
                }
            };
            if speed != Speed::Fast {
                owed = 0;
            }
            if speed == Speed::Paused || rewinding {
                self.shared.input_latched.store(0, Ordering::Relaxed);
            }
            let latched = if !rewinding && ceiling > 0 {
                self.shared.input_latched.swap(0, Ordering::Relaxed)
            } else {
                0
            };
            let first_input = ButtonMask(live_input | latched);
            ft::instant(ev::EMU_INPUT, i64::from(first_input.0));
            crate::latency::emu_frame(first_input.0);
            if rewinding {
                let _s = ft::span(ev::EMU_REWIND, 0);
                if let Some(state) = rewind.pop() {
                    if let Err(e) = core.unserialize(&state) {
                        eprintln!("slot: rewind: {e}");
                    }
                    if let Some(t) = &mut tracker {
                        t.reset(core.as_mut());
                    }
                    core.set_frame_skip(false);
                    core.run_frame(ButtonMask(0));
                    self.publish_core(core.as_mut());
                }
                self.shared
                    .rewind_fill
                    .store(rewind.fill(), Ordering::Relaxed);
                let _ = core.take_audio();
            } else if ceiling > 0 {
                let one = FAST_TARGET.saturating_sub(post_cost);
                if speed == Speed::Fast {
                    span = cost.span(one, ceiling);
                }
                let ceiling = ceiling * span;
                let budget = one + period * (span - 1);
                let began = Instant::now();
                let mut ran = 0u32;
                let (mut skipped, mut drawn) = (None::<Duration>, Duration::ZERO);
                let mut shown = false;
                loop {
                    ran += 1;
                    let last = ran >= ceiling || cost.last(began.elapsed(), budget);
                    let raw_input = if ran == 1 {
                        first_input
                    } else {
                        ButtonMask(live_input)
                    };
                    let input = match self.shared.turbo.load(Ordering::Relaxed) {
                        true => raw_input.turbo(turbo_frame),
                        false => raw_input,
                    };
                    turbo_frame = turbo_frame.wrapping_add(1);
                    core.set_frame_skip(!last);
                    ft::instant(ev::EMU_SKIP, i64::from(!last));
                    let frame_began = Instant::now();
                    ft::instant(ev::EMU_FRAME_BEGAN, i64::from(ran));
                    match cable.as_mut() {
                        Some(c) => {
                            if self.shared.netplay_fail.load(Ordering::Relaxed) != 0 {
                                break;
                            }
                            let mut sampled = false;
                            if c.can_sample() {
                                if let Some(t) = transport.as_deref_mut() {
                                    t.send(NETPACKET_RELIABLE, &c.sample(input));
                                }
                                sampled = true;
                            }
                            let waited = Instant::now();
                            let cable_wait_span = ft::span(ev::EMU_CABLE_WAIT, 0);
                            let ready = loop {
                                if !sampled && c.can_sample() {
                                    if let Some(t) = transport.as_deref_mut() {
                                        t.send(NETPACKET_RELIABLE, &c.sample(input));
                                    }
                                    sampled = true;
                                }
                                if let Some(pair) = c.ready() {
                                    break Some(pair);
                                }
                                if c.has_control() || began.elapsed() + cost.draw > budget {
                                    break None;
                                }
                                if let Some(t) = transport.as_deref_mut() {
                                    while let Some(buf) = t.try_recv() {
                                        c.accept(&buf);
                                    }
                                }
                                std::thread::sleep(Duration::from_micros(250));
                            };
                            drop(cable_wait_span);
                            cable_stats.wait += waited.elapsed();
                            match ready {
                                Some((p0, p1)) => {
                                    let _s = ft::span(ev::EMU_RUN_LINKED, 0);
                                    core.run_frame_linked(p0, p1);
                                    c.advance();
                                    if !transport.as_ref().is_some_and(|t| t.is_closed()) {
                                        self.shared.link_lost.store(false, Ordering::Relaxed);
                                    }
                                    self.shared.linked.fetch_add(1, Ordering::Relaxed);
                                    // The two machines of a lockstep pair are this end's and the
                                    // peer's: now and then each sums its own memory and the two
                                    // are compared, so one that has drifted apart is caught
                                    // rather than run on with.
                                    let frame = c.frame();
                                    if c.lockstep_session()
                                        && frame.is_multiple_of(cable::CHECK_FRAMES)
                                    {
                                        if let Some(sum) = core.ram_sum() {
                                            c.sum(frame, sum);
                                            if let Some(t) = transport.as_deref_mut() {
                                                t.send(
                                                    NETPACKET_RELIABLE,
                                                    &cable::sum_packet(frame, sum),
                                                );
                                            }
                                        }
                                    }
                                }
                                None => {
                                    cable_stats.stalls += 1;
                                    c.stall();
                                    let closed = transport.as_ref().is_some_and(|t| t.is_closed());
                                    self.shared
                                        .link_lost
                                        .store(closed || c.lost(), Ordering::Relaxed);
                                    break;
                                }
                            }
                        }
                        None => {
                            match ahead {
                                0 if speed == Speed::Normal => {
                                    // One frame a present: the core can go on with it while
                                    // this one shows.
                                    let _s = ft::span(ev::EMU_RUN_OVERLAPPED, 0);
                                    core.run_frame_overlapped(input)
                                }
                                0 => {
                                    let _s = ft::span(ev::EMU_RUN_FRAME, 0);
                                    core.run_frame(input)
                                }
                                _ => {
                                    let ran_ahead = {
                                        let _s = ft::span(ev::EMU_RUN_AHEAD, i64::from(ahead));
                                        runahead.run(core.as_mut(), input, ahead)
                                    };
                                    match ran_ahead {
                                        Ok(()) => shown = true,
                                        Err(e) => {
                                            eprintln!("slot: run-ahead: {e}, off for this game");
                                            runahead.refused = true;
                                        }
                                    }
                                }
                            }
                            // Run-ahead ends back on the frame the game is really at.
                            if let Some(t) = tracker.as_mut() {
                                let _s = ft::span(ev::EMU_TRACKER_FRAME, 0);
                                t.frame(core.as_mut());
                            }
                        }
                    }
                    let took = frame_began.elapsed();
                    ft::counter(ev::EMU_FRAME_NS, took.as_nanos() as i64);
                    if last {
                        drawn = took;
                    } else {
                        skipped = Some(skipped.map_or(took, |w| w.max(took)));
                    }
                    if last {
                        break;
                    }
                }
                let core_time = began.elapsed();
                ft::counter(ev::EMU_CORE_NS, core_time.as_nanos() as i64);
                ft::counter(ev::EMU_RAN, i64::from(ran));
                self.shared
                    .frames_run
                    .fetch_add(u64::from(ran), Ordering::Relaxed);
                ft::counter(ev::EMU_SPAN, i64::from(span));
                if ahead == 0 {
                    ft::counter(
                        ev::EMU_COST_SKIPPED_NS,
                        skipped.map_or(-1, |d| d.as_nanos() as i64),
                    );
                    ft::counter(ev::EMU_COST_DRAWN_NS, drawn.as_nanos() as i64);
                    cost.measured(skipped, drawn);
                    ft::counter(ev::EMU_COST_DRAW_NS, cost.draw.as_nanos() as i64);
                }
                if cable.is_some() {
                    cable_stats.presents += 1;
                    cable_stats.core += core_time;
                    if cable_stats.said.elapsed() >= Duration::from_secs(5) {
                        let secs = cable_stats.said.elapsed().as_secs_f32();
                        let (fps, core_ms, wait_ms, present_ms) = (
                            cable_stats.presents.saturating_sub(cable_stats.stalls) as f32 / secs,
                            cable_stats.core.as_secs_f32() * 1000.0 / cable_stats.presents as f32,
                            cable_stats.wait.as_secs_f32() * 1000.0 / cable_stats.presents as f32,
                            secs * 1000.0 / cable_stats.presents as f32,
                        );
                        let lockstep = cable.as_ref().is_some_and(Cable::lockstep_session);
                        let (checks, resyncs) =
                            cable.as_ref().map_or((0, 0), |c| (c.checks(), c.resyncs()));
                        match lockstep {
                            // A netplay pair's own line, with what says how the two machines
                            // have been held together: the frames they have stepped together,
                            // the checks made and the times a drift was put right.
                            true => eprintln!(
                                "slot: netplay: {} presents, {} stalled, {fps:.1} fps, {core_ms:.1} ms core ({wait_ms:.1} ms waiting) of {present_ms:.1} ms present, {} frames linked, {checks} desync checks, {resyncs} resyncs",
                                cable_stats.presents,
                                cable_stats.stalls,
                                self.shared.linked.load(Ordering::Relaxed),
                            ),
                            false => eprintln!(
                                "slot: cable: {} presents, {} stalled, {fps:.1} fps, {core_ms:.1} ms core ({wait_ms:.1} ms waiting) of {present_ms:.1} ms present",
                                cable_stats.presents, cable_stats.stalls,
                            ),
                        }
                        cable_stats.reset();
                    }
                }
                fast_span = Some((began, core_time));
                if speed != Speed::Fast {
                    ff = (0, 0, Duration::ZERO, Instant::now());
                } else if crate::session::trace() {
                    ff = (ff.0 + 1, ff.1 + ran, ff.2 + core_time, ff.3);
                    if ff.0 == 300 {
                        let secs = ff.3.elapsed().as_secs_f32();
                        eprintln!(
                            "slot: ff: {:.1} frames a present, {:.0} fps, {:.1} ms core of {:.1} ms present, {:.1} ms after",
                            ff.1 as f32 / 300.0,
                            ff.1 as f32 / secs,
                            ff.2.as_secs_f32() * 1000.0 / 300.0,
                            secs * 1000.0 / 300.0,
                            post_cost.as_secs_f32() * 1000.0,
                        );
                        ff = (0, 0, Duration::ZERO, Instant::now());
                    }
                }
                flush_outbound(&mut transport, &link);
                match shown {
                    true => self.publish_copied(&runahead.video, runahead.shape),
                    false => self.publish_core(core.as_mut()),
                }
                if core.av_info() != av {
                    av = core.av_info();
                    period = frame_period(av.fps);
                    self.shared
                        .core_fps_milli
                        .store((av.fps * 1000.0).round() as u32, Ordering::Relaxed);
                    resampler = Resampler::new(core_hz(av, period), device_hz);
                    level.reset();
                    last_audio = Instant::now();
                    deadline = Instant::now();
                    eprintln!(
                        "slot: emu: the core now runs at {:.3} fps, {:.0} Hz",
                        av.fps, av.sample_rate
                    );
                }
                self.frame_done(served);

                since_snapshot += 1;
                if cable.is_some()
                    || speed == Speed::Fast
                    || !self.shared.recording.load(Ordering::Relaxed)
                {
                    since_snapshot = 0;
                }
                if since_snapshot >= SNAPSHOT_EVERY {
                    since_snapshot = 0;
                    ft::begin(ev::EMU_SNAPSHOT, 0);
                    let state = match shown {
                        true => Ok(std::mem::take(&mut runahead.state)),
                        false => core.serialize(),
                    };
                    ft::end(
                        ev::EMU_SNAPSHOT,
                        state.as_ref().map_or(-1, |s| s.len() as i64),
                    );
                    if let Ok(state) = state {
                        let _s = ft::span(ev::EMU_REWIND_PUSH, 0);
                        rewind.push(state);
                        self.shared
                            .rewind_fill
                            .store(rewind.fill(), Ordering::Relaxed);
                    }
                }

                ft::begin(ev::EMU_TAKE_AUDIO, 0);
                let audio = if shown {
                    std::mem::take(&mut runahead.audio)
                } else {
                    core.take_audio()
                };
                ft::end(ev::EMU_TAKE_AUDIO, (audio.len() / 2) as i64);
                if speed == Speed::Normal || ff_sound {
                    let target = drc_target(ring.capacity_frames());
                    let queued = ring.game_queued_frames();
                    if lock && scale == 0.0 {
                        scale = self.shared.present_ns.load(Ordering::Relaxed) as f64
                            / PRESENT.as_nanos() as f64;
                    }
                    ft::counter(ev::EMU_RING_QUEUED, queued as i64);
                    ft::counter(ev::EMU_RING_TARGET, target as i64);
                    let base = if lock { scale } else { 1.0 };
                    let base = base * f64::from(span) / f64::from(ran);
                    let now = Instant::now();
                    let dt = now.saturating_duration_since(last_audio).as_secs_f64();
                    last_audio = now;
                    let trim = match speed {
                        Speed::Normal if ring.sample_rate() > 0 && !ring.is_opening() => {
                            level.push(dt, queued, target)
                        }
                        Speed::Normal => 1.0,
                        _ => {
                            level.reset();
                            1.0
                        }
                    };
                    let total = base * trim;
                    ft::counter(ev::EMU_DT_NS, (dt * 1e9) as i64);
                    ft::counter(ev::EMU_TRIM_PPM, ((trim - 1.0) * 1e6) as i64);
                    ft::counter(ev::EMU_RATIO_PPM, ((total - 1.0) * 1e6) as i64);
                    ft::begin(ev::EMU_RESAMPLE, (audio.len() / 2) as i64);
                    resampler.set_ratio(total);
                    resampler.process(&audio, &mut out);
                    crate::audio::volume::apply(
                        &mut out,
                        self.shared.volume.load(Ordering::Relaxed),
                    );
                    ft::end(ev::EMU_RESAMPLE, (out.len() / 2) as i64);
                    ft::begin(ev::EMU_RING_PUSH, (out.len() / 2) as i64);
                    ring.push_blocking(&out);
                    ft::end(ev::EMU_RING_PUSH, ring.queued_frames() as i64);
                    paced += 1;
                    if crate::session::trace() && paced.is_multiple_of(TRACE_EVERY) {
                        let (dropped, starved) = (ring.overruns(), ring.underruns());
                        eprintln!(
                            "slot: audio: {queued}/{target} queued, {dropped} dropped, {starved} starved, locked {lock} at {scale:.5}, rate {total:.4} (trim {trim:.4})"
                        );
                    }
                }
            }

            if ceiling == 0 || rewinding || cable.is_some() {
                if let Some(t) = &mut tracker {
                    let _s = ft::span(ev::EMU_TRACKER_IDLE, 0);
                    t.idle(core.as_mut());
                }
            }
            if let Some((began, core_time)) = fast_span.take() {
                post_cost = blend(post_cost, began.elapsed().saturating_sub(core_time));
                ft::counter(ev::EMU_POST_COST_NS, post_cost.as_nanos() as i64);
            }
            self.frame_done(served);
            if lock {
                let patience = if stalled { period } else { STALL };
                let until = Instant::now() + patience;
                loop {
                    ft::begin(ev::EMU_TICK_WAIT, served as i64);
                    let waited = self.next_tick(served, until);
                    ft::end(
                        ev::EMU_TICK_WAIT,
                        match waited {
                            Wait::Tick(tick) => tick as i64,
                            Wait::Request => -1,
                            Wait::Late => -2,
                        },
                    );
                    match waited {
                        Wait::Tick(tick) => {
                            ft::counter(ev::EMU_TICK_GAP, (tick - served) as i64);
                            served = tick;
                            stalled = false;
                            if let Some(measured) = rate.served(Instant::now(), tick) {
                                scale = measured;
                                ft::counter(ev::EMU_SCALE_PPM, ((measured - 1.0) * 1e6) as i64);
                            }
                        }
                        Wait::Request => {
                            ft::instant(ev::EMU_WAIT_REQUEST, served as i64);
                            self.shared.beat();
                            for cmd in self.cmds.try_iter() {
                                self.command(
                                    cmd,
                                    core.as_mut(),
                                    &mut tracker,
                                    &rom,
                                    &mut transport,
                                    &mut cable,
                                    &mut cable_stats,
                                    &link,
                                );
                            }
                            continue;
                        }
                        Wait::Late => {
                            ft::instant(ev::EMU_WAIT_LATE, served as i64);
                            rate.stalled();
                            stalled = true;
                        }
                    }
                    break;
                }
                ticked = true;
                continue;
            }
            ticked = false;
            deadline += period * span;
            let now = Instant::now();
            match deadline.checked_duration_since(now) {
                Some(wait) => {
                    let _s = ft::span(ev::EMU_SLEEP, wait.as_nanos() as i64);
                    std::thread::sleep(wait)
                }
                None => {
                    ft::instant(
                        ev::EMU_DEADLINE_MISS,
                        now.duration_since(deadline).as_nanos() as i64,
                    );
                    deadline = now
                }
            }
        }
        for cmd in self.cmds.try_iter() {
            self.apply(cmd, core.as_mut(), &rom, &mut transport, &mut cable, &link);
        }
        ring.set_muted(false);
        ring.set_idle(true);
        let (dropped, starved) = (ring.overruns(), ring.underruns());
        if dropped > 0 || starved > 0 || crate::session::trace() {
            eprintln!("slot: audio: {dropped} samples dropped, {starved} starved");
        }
    }

    /// A command as the loop takes it, with the tracker and session stats for those that are theirs.
    #[allow(clippy::too_many_arguments)]
    fn command(
        &self,
        cmd: Cmd,
        core: &mut dyn RetroCore,
        tracker: &mut Option<Tracker>,
        rom: &Path,
        transport: &mut Option<Box<dyn LinkChannel>>,
        cable: &mut Option<Cable>,
        cable_stats: &mut CableStats,
        link: &Link,
    ) {
        match cmd {
            Cmd::Cheevos(start) => {
                let _s = ft::span(ev::EMU_CHEEVOS_START, 0);
                *tracker = Tracker::start(start, rom, core)
            }
            Cmd::Softcore => {
                if let Some(t) = tracker {
                    t.softcore(core);
                }
            }
            Cmd::PauseWait(reply) => {
                let wait = tracker.as_mut().map_or(0, |t| t.pause_wait(core));
                let _ = reply.send(wait);
            }
            Cmd::Load(_) => {
                self.apply(cmd, core, rom, transport, cable, link);
                if let Some(t) = tracker {
                    t.reset(core);
                }
            }
            Cmd::BeginCable(..) => {
                cable_stats.reset();
                self.apply(cmd, core, rom, transport, cable, link);
            }
            Cmd::EndLink => {
                let was_cable = cable.is_some();
                cable_stats.reset();
                self.apply(cmd, core, rom, transport, cable, link);
                // Achievements paused while linked; re-baseline delta memory on both ends so
                // resuming does not compare RAM from before the session against current RAM.
                if was_cable {
                    if let Some(t) = tracker {
                        t.reset(core);
                    }
                }
            }
            cmd => self.apply(cmd, core, rom, transport, cable, link),
        }
    }

    fn apply(
        &self,
        cmd: Cmd,
        core: &mut dyn RetroCore,
        rom: &Path,
        transport: &mut Option<Box<dyn LinkChannel>>,
        cable: &mut Option<Cable>,
        link: &Link,
    ) {
        let _s = ft::span(ev::EMU_APPLY, cmd.kind());
        match cmd {
            Cmd::Save(reply) => match core.serialize() {
                Ok(state) => {
                    let _ = reply.send(self.for_card(state));
                }
                Err(e) => eprintln!("slot: {e}"),
            },
            Cmd::Load(state) => {
                if let Err(e) = core.unserialize(&self.for_core(state)) {
                    eprintln!("slot: {e}");
                }
            }
            Cmd::Refresh => match core.serialize() {
                Ok(state) => {
                    core.set_frame_skip(true);
                    core.run_frame(ButtonMask(0));
                    core.set_frame_skip(false);
                    core.run_frame(ButtonMask(0));
                    self.publish_core(&mut *core);
                    let _ = core.take_audio();
                    if let Err(e) = core.unserialize(&state) {
                        eprintln!("slot: refresh: {e}");
                    }
                }
                Err(e) => eprintln!("slot: refresh: {e}"),
            },
            Cmd::Cheats(cheats) => core.set_cheats(&cheats),
            Cmd::Sav(reply) => {
                let _ = reply.send(core.save_ram());
            }
            Cmd::Thumb(reply) => {
                let _ = reply.send(crate::thumb::png(core.video_xrgb8888(), core.video_size()));
            }
            Cmd::BeginLink(client_id, t) => {
                self.clear_link_flags();
                link.clear();
                core.start_link(client_id);
                link.set_active(true);
                *transport = Some(t);
            }
            Cmd::BeginCable(play, t) => {
                self.clear_link_flags();
                core.set_sticks(0, [0; 4]);
                core.set_sticks(1, [0; 4]);
                let mut wire = t;
                let mut c = match play {
                    LinkPlay::CoreLink => Cable::new(0),
                    LinkPlay::Paired { player } => Cable::new(player),
                    LinkPlay::Lockstep { player } => Cable::lockstep(player),
                };
                match play {
                    // The core's own link is not a cable session at all.
                    LinkPlay::CoreLink => {}
                    // mGBA runs both machines itself, so its state is the pair of them and goes
                    // over as it is, the moment the session starts.
                    LinkPlay::Paired { player: 0 } => {
                        let _ = send_state(core, wire.as_mut(), None, "cable");
                    }
                    LinkPlay::Paired { .. } => {}
                    LinkPlay::Lockstep { .. } => {
                        // Two copies of one core: the second port is the other device's pad,
                        // and both ends say what they are running before any machine goes over.
                        core.use_second_port();
                        let id = core.core_id();
                        let hello = cable::Hello {
                            protocol: cable::PROTOCOL,
                            core: id.0,
                            version: id.1,
                            rom: cable::rom_sum(rom),
                        };
                        eprintln!(
                            "slot: netplay: player {} on {} {}, game {}",
                            play.player() + 1,
                            hello.core,
                            hello.version,
                            match hello.rom {
                                Some((sum, bytes)) => format!("{sum:08x} of {bytes} bytes"),
                                None => "unknown".to_string(),
                            },
                        );
                        wire.send(NETPACKET_RELIABLE, &hello.encode());
                        c.arm(hello);
                    }
                }
                *cable = Some(c);
                *transport = Some(wire);
            }
            Cmd::SetOption(key, value) => {
                core.set_option(&key, &value);
            }
            Cmd::Options(reply) => {
                let _ = reply.send(core.core_options());
            }
            // Taken by `command`, which has the tracker.
            Cmd::Cheevos(_) | Cmd::Softcore | Cmd::PauseWait(_) => {}
            Cmd::SetDisk(index) => match core.set_disk(index) {
                Ok(()) => eprintln!("slot: emu: disc {} is in", index + 1),
                Err(e) => eprintln!("slot: emu: disc {}: {e}", index + 1),
            },
            Cmd::EndLink => {
                self.clear_link_flags();
                *cable = None;
                core.stop_link();
                if let Some(t) = transport.as_mut() {
                    t.send_end();
                }
                *transport = None;
                link.clear();
                link.set_active(false);
            }
        }
    }

    /// Puts the flags and counters a session raises back for the next one.
    fn clear_link_flags(&self) {
        self.shared.link_lost.store(false, Ordering::Relaxed);
        self.shared.peer_ended.store(false, Ordering::Relaxed);
        self.shared.bios_mismatch.store(false, Ordering::Relaxed);
        self.shared.netplay_fail.store(0, Ordering::Relaxed);
        self.shared.linked.store(0, Ordering::Relaxed);
        self.shared.netplay_resyncs.store(0, Ordering::Relaxed);
    }

    /// Records the first fatal netplay refusal and notifies the peer so both ends show the
    /// right toast rather than a generic disconnect.
    fn fail_netplay(&self, wire: &mut dyn LinkChannel, reject: cable::Reject) {
        if self.shared.netplay_fail.load(Ordering::Relaxed) == 0 {
            eprintln!("slot: netplay: refused: {reject:?}");
            wire.send(NETPACKET_RELIABLE, &cable::reject_packet(reject));
            self.shared
                .netplay_fail
                .store(reject.code(), Ordering::Relaxed);
        }
    }

    fn frame_done(&self, served: u64) {
        ft::instant(ev::EMU_FRAME_DONE, served as i64);
        let mut clock = self.shared.clock.lock().unwrap_or_else(|e| e.into_inner());
        if clock.done < served {
            clock.done = served;
            self.shared.clocked.notify_all();
        }
    }

    fn current_tick(&self) -> u64 {
        self.shared
            .clock
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .tick
    }

    fn next_tick(&self, served: u64, until: Instant) -> Wait {
        let mut clock = self.shared.clock.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if clock.tick > served {
                return Wait::Tick(clock.tick);
            }
            if self.shared.requested.swap(false, Ordering::AcqRel) {
                return Wait::Request;
            }
            let Some(left) = until.checked_duration_since(Instant::now()) else {
                return Wait::Late;
            };
            if self.shared.stop.load(Ordering::Relaxed)
                || !self.shared.driven.load(Ordering::Relaxed)
            {
                return Wait::Late;
            }
            clock = match self.shared.clocked.wait_timeout(clock, left) {
                Ok((c, _)) => c,
                Err(e) => e.into_inner().0,
            };
        }
    }

    /// Publishes `picture` as the frame to show next, and says which frame it is.
    fn publish(&self, picture: Picture, shape: Shape) -> u64 {
        let seq = self.frames.publish(picture, shape);
        self.shared.published.fetch_add(1, Ordering::Relaxed);
        crate::latency::published();
        seq
    }

    /// Publishes the picture of `video`, copied out of the core's buffer, the trace's span
    /// around the copy.
    fn publish_copied(&self, video: &[u8], shape: Shape) {
        ft::begin(ev::EMU_PUBLISH, video.len() as i64);
        let mut buf = self.frames.take_write();
        buf.clear();
        buf.extend_from_slice(video);
        let seq = self.publish(Picture::bytes(buf), shape);
        ft::end(ev::EMU_PUBLISH, seq as i64);
    }

    /// Publishes the frame the core last ran: as the buffer its own process left it in, for a
    /// frontend that draws one where it is, else as pixels copied out of it. 1.2 MB a frame
    /// through the CPU is most of what the emu thread has left over a frame's worth of time, so
    /// the copy is only made when the frontend has no use for the buffer itself.
    fn publish_core(&self, core: &mut dyn RetroCore) {
        let shape = shape_of(core);
        if self.shared.drawable.load(Ordering::Relaxed) != DRAWABLE_NO {
            let have = self.shared.have_generation.load(Ordering::Relaxed);
            if let Some(mut picture) = core.picture(false) {
                if have != picture.generation {
                    match core.picture(true) {
                        Some(fresh) => picture = fresh,
                        // The buffers cannot be duplicated: the pixels will have to do.
                        None => return self.publish_copied(core.video_xrgb8888(), shape),
                    }
                }
                let shared = SharedPicture {
                    generation: picture.generation,
                    index: picture.index,
                    width: picture.width,
                    height: picture.height,
                    fds: picture.fds,
                };
                let bytes = shape.width as i64 * shape.height as i64 * 4;
                match self.shared.drawable.load(Ordering::Relaxed) {
                    // The frontend draws the core's own buffer: the frame is published with not
                    // one pixel of it copied.
                    DRAWABLE_YES => {
                        ft::begin(ev::EMU_PUBLISH, bytes);
                        let seq = self.publish(Picture::shared(shared), shape);
                        ft::end(ev::EMU_PUBLISH, seq as i64);
                    }
                    // Not known to be drawable yet: the pixels come with it, so the frame is
                    // shown either way while the frontend finds out.
                    _ => {
                        ft::begin(ev::EMU_PUBLISH, bytes);
                        let mut buf = self.frames.take_write();
                        buf.clear();
                        buf.extend_from_slice(core.video_xrgb8888());
                        let seq = self.publish(Picture::both(buf, shared), shape);
                        ft::end(ev::EMU_PUBLISH, seq as i64);
                    }
                }
                return;
            }
        }
        self.publish_copied(core.video_xrgb8888(), shape);
    }

    fn speed(&self) -> Speed {
        Speed::from_u8(self.shared.speed.load(Ordering::Relaxed))
    }
}

fn flush_outbound(transport: &mut Option<Box<dyn LinkChannel>>, link: &Link) {
    let Some(t) = transport.as_deref_mut() else {
        return;
    };
    while let Some(packet) = link.take_outbound() {
        t.send(NETPACKET_RELIABLE, &packet);
    }
}

struct CableStats {
    presents: u32,
    stalls: u32,
    said: Instant,
    core: Duration,
    wait: Duration,
}

impl CableStats {
    fn new() -> Self {
        CableStats {
            presents: 0,
            stalls: 0,
            said: Instant::now(),
            core: Duration::ZERO,
            wait: Duration::ZERO,
        }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }
}

/// Puts this end's machine on the wire for the joiner to carry on from, in chunks. `who` names
/// the session in the log: "cable" for mGBA's own pair of machines, "netplay" for the lockstep
/// one that is two copies of a core. Returns `false` if the core refused to serialize.
fn send_state(
    core: &mut dyn RetroCore,
    wire: &mut dyn LinkChannel,
    frame: Option<u64>,
    who: &str,
) -> bool {
    match core.serialize() {
        Ok(state) => {
            eprintln!("slot: {who}: sending {} bytes of state", state.len());
            let packets = match frame {
                Some(f) => cable::state_packets_at(f, &state),
                None => cable::state_packets(&state),
            };
            for p in packets {
                wire.send(NETPACKET_RELIABLE, &p);
            }
            true
        }
        Err(e) => {
            eprintln!("slot: {who}: the core would not serialize: {e}");
            false
        }
    }
}

fn shape_of(core: &dyn RetroCore) -> Shape {
    let (width, height) = core.video_size();
    Shape {
        width,
        height,
        aspect: core.display_aspect(),
        rotation: core.rotation(),
    }
}

/// How long one emulated frame lasts: always the core's exact content frame rate so cores never
/// overclock to the panel's refresh rate or pitch-shift their audio, falling back to 60 Hz only
/// when the core reports no rate.
fn frame_period(fps: f64) -> Duration {
    if fps <= 0.0 || !fps.is_finite() {
        return PRESENT;
    }
    Duration::from_secs_f64(1.0 / fps)
}

/// The rate the core's audio has to be read at for it to last exactly one period a frame.
fn core_hz(av: AvInfo, period: Duration) -> f64 {
    match av.fps {
        fps if fps > 0.0 => av.sample_rate / (fps * period.as_secs_f64()),
        _ => av.sample_rate,
    }
}

fn pack_sticks(sticks: Sticks) -> u64 {
    sticks.iter().enumerate().fold(0, |packed, (i, &axis)| {
        packed | (u64::from(axis as u16) << (i * 16))
    })
}

fn unpack_sticks(packed: u64) -> Sticks {
    std::array::from_fn(|i| (packed >> (i * 16)) as u16 as i16)
}

fn blend(estimate: Duration, measured: Duration) -> Duration {
    (estimate * (COST_BLEND - 1) + measured) / COST_BLEND
}

struct FrameCost {
    skip: Duration,
    draw: Duration,
    seeded: bool,
}

impl FrameCost {
    fn seed() -> Self {
        FrameCost {
            skip: PRESENT,
            draw: PRESENT,
            seeded: true,
        }
    }

    fn last(&self, elapsed: Duration, budget: Duration) -> bool {
        elapsed + self.skip + self.draw > budget
    }

    fn frames(&self, budget: Duration, ceiling: u32) -> u32 {
        let mut elapsed = Duration::ZERO;
        let mut ran = 0;
        loop {
            ran += 1;
            let last = ran >= ceiling || self.last(elapsed, budget);
            elapsed += if last { self.draw } else { self.skip };
            if last {
                return ran;
            }
        }
    }

    fn span(&self, budget: Duration, ceiling: u32) -> u32 {
        if self.seeded {
            return 1;
        }
        if self.frames(budget, ceiling) < ceiling {
            2
        } else {
            1
        }
    }

    fn measured(&mut self, skip: Option<Duration>, draw: Duration) {
        if self.seeded {
            self.seeded = false;
            self.draw = draw;
            self.skip = skip.unwrap_or(draw).min(draw);
            return;
        }
        let follow = |estimate: Duration, seen: Duration| {
            if seen > estimate {
                seen
            } else {
                blend(estimate, seen)
            }
        };
        self.draw = follow(self.draw, draw);
        self.skip = match skip {
            Some(skip) => follow(self.skip, skip),
            None => self.skip.min(self.draw),
        };
    }
}

#[derive(Default)]
struct RunAhead {
    state: Vec<u8>,
    video: Vec<u8>,
    shape: Shape,
    audio: Vec<i16>,
    refused: bool,
}

impl RunAhead {
    fn run(
        &mut self,
        core: &mut dyn RetroCore,
        input: ButtonMask,
        frames: u32,
    ) -> Result<(), CoreError> {
        core.set_frame_skip(true);
        core.run_frame(input);
        self.state = core.serialize()?;
        for left in (0..frames).rev() {
            let _ = core.take_audio();
            core.set_frame_skip(left > 0);
            core.run_frame(input);
        }
        self.audio = core.take_audio();
        self.video.clear();
        self.video.extend_from_slice(core.video_xrgb8888());
        self.shape = shape_of(core);
        core.unserialize(&self.state)
    }
}

struct TickRate {
    began: Instant,
    start_tick: u64,
    clean: bool,
}

impl TickRate {
    fn new(now: Instant, tick: u64) -> Self {
        TickRate {
            began: now,
            start_tick: tick,
            clean: true,
        }
    }

    fn restart(&mut self, now: Instant, tick: u64) {
        *self = TickRate::new(now, tick);
    }

    fn stalled(&mut self) {
        self.clean = false;
    }

    fn served(&mut self, now: Instant, tick: u64) -> Option<f64> {
        let ticks = tick.saturating_sub(self.start_tick);
        if ticks < u64::from(RATE_WINDOW) {
            return None;
        }
        let present = (now - self.began).as_secs_f64() / ticks as f64;
        let clean = self.clean;
        self.restart(now, tick);
        clean.then(|| present / PRESENT.as_secs_f64())
    }
}

fn drain_transport(transport: &mut dyn LinkChannel, link: &Link, cap: u32) {
    for _ in 0..cap {
        let Some(packet) = transport.try_recv() else {
            break;
        };
        link.push_inbound(packet);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slot_retro::{LoopbackLink, MockCore};

    const PANEL: Duration = Duration::from_micros(16_760);

    /// Retro8 on 4 Giga Boss Fights: a first frame that never ends.
    struct Hangs(MockCore);

    impl RetroCore for Hangs {
        fn load(&mut self, rom: &Path) -> Result<(), CoreError> {
            self.0.load(rom)
        }
        fn run_frame(&mut self, _input: ButtonMask) {
            loop {
                std::thread::park();
            }
        }
        fn video_xrgb8888(&self) -> &[u8] {
            self.0.video_xrgb8888()
        }
        fn take_audio(&mut self) -> Vec<i16> {
            self.0.take_audio()
        }
        fn serialize(&mut self) -> Result<Vec<u8>, CoreError> {
            self.0.serialize()
        }
        fn unserialize(&mut self, data: &[u8]) -> Result<(), CoreError> {
            self.0.unserialize(data)
        }
        fn save_ram(&self) -> Option<Vec<u8>> {
            self.0.save_ram()
        }
        fn load_save_ram(&mut self, data: &[u8]) -> Result<(), CoreError> {
            self.0.load_save_ram(data)
        }
        fn av_info(&self) -> AvInfo {
            self.0.av_info()
        }
    }

    #[test]
    fn a_hung_core_fails_and_is_left_without_holding_up_the_frontend() {
        use crate::audio::{AudioSink, StubSink};
        let mut sink = StubSink::new();
        sink.open(32_768).expect("the stub refused to open");
        let emu = EmuHandle::spawn(
            Box::new(Hangs(MockCore::new())),
            PathBuf::from("mock"),
            sink.ring(),
            None,
            None,
        );
        emu.set_speed(Speed::Normal);
        let began = Instant::now();
        while emu.state() != CoreState::Failed {
            assert!(
                began.elapsed() < Duration::from_secs(5),
                "a hung core was never failed"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            emu.failure().as_deref(),
            Some("The core froze and stopped responding")
        );
        let snapshot = emu.snapshot();
        let asked = Instant::now();
        assert_eq!(snapshot.state(), None);
        assert_eq!(snapshot.save_ram(), None);
        assert_eq!(snapshot.pause_wait(), 0);
        assert!(asked.elapsed() < Duration::from_secs(2));
        drop(emu);
        assert!(abandoned(), "the hung core's thread was not left");
    }

    #[test]
    fn every_core_runs_at_its_exact_content_frame_rate() {
        for fps in [59.7275, 60.0988, 59.922, 59.94, 60.25, 50.0, 75.47] {
            let period = frame_period(fps);
            assert!(
                (period.as_secs_f64() - 1.0 / fps).abs() < 1e-9,
                "{fps} fps ran at {:?} instead of exact content rate",
                period
            );
        }
        assert_eq!(
            frame_period(0.0),
            PRESENT,
            "an unknown rate must not stall the loop"
        );
    }

    #[test]
    fn audio_is_never_stretched_away_from_exact_content_rate() {
        for (fps, sample_rate) in [
            (59.7275, 32_768.0),
            (60.0988, 44_100.0),
            (59.1856, 44_100.0),
            (50.0, 44_100.0),
            (75.47, 44_100.0),
        ] {
            let av = AvInfo { fps, sample_rate };
            assert!(
                (core_hz(av, frame_period(av.fps)) - sample_rate).abs() < 1e-3,
                "audio rate was shifted for {fps} fps / {sample_rate} Hz"
            );
        }
    }

    #[test]
    fn sticks_survive_the_trip_through_one_atomic() {
        for sticks in [
            [0; 4],
            [i16::MIN, i16::MAX, -1, 1],
            [123, -4567, 32_000, -32_000],
        ] {
            assert_eq!(unpack_sticks(pack_sticks(sticks)), sticks);
        }
    }

    fn frames_in(cost: &FrameCost, budget: Duration, ceiling: u32) -> u32 {
        cost.frames(budget, ceiling)
    }

    #[test]
    fn a_core_that_cannot_reach_its_ceiling_in_one_refresh_spans_two() {
        let cost = FrameCost {
            skip: ms(4.8),
            draw: ms(5.7),
            seeded: false,
        };
        assert_eq!(cost.span(ms(11.9), 6), 2);
        assert!(frames_in(&cost, ms(11.9) + PRESENT, 12) >= 5);
    }

    #[test]
    fn an_unmeasured_core_keeps_one_refresh() {
        let cost = FrameCost::seed();
        assert_eq!(cost.span(ms(11.9), 6), 1);
    }

    #[test]
    fn a_core_that_reaches_its_ceiling_keeps_one_refresh() {
        let cost = FrameCost {
            skip: ms(1.2),
            draw: ms(2.0),
            seeded: false,
        };
        assert_eq!(cost.span(ms(11.9), 6), 1);
    }

    #[test]
    fn run_ahead_keeps_the_picture_and_sound_it_shows_and_puts_the_game_back() {
        for frames in 1..=u32::from(RUN_AHEAD_MAX) {
            let mut core = MockCore::new();
            let mut runahead = RunAhead::default();
            for real in 1..=3u64 {
                runahead
                    .run(&mut core, ButtonMask(0), frames)
                    .expect("the mock always saves and loads");
                let shown = real + u64::from(frames);
                let mut reference = MockCore::new();
                reference
                    .unserialize(&(shown - 1).to_le_bytes())
                    .expect("the reference refused its frame");
                reference.run_frame(ButtonMask(0));
                assert_eq!(
                    core.serialize().expect("the mock always saves"),
                    real.to_le_bytes(),
                    "at {frames} the game is not back on frame {real}"
                );
                assert!(
                    runahead.video == reference.video_xrgb8888(),
                    "at {frames} the picture kept is not frame {shown}"
                );
                assert!(
                    runahead.audio == reference.take_audio(),
                    "at {frames} the sound kept is not frame {shown}'s alone"
                );
            }
        }
    }

    fn ms(ms: f64) -> Duration {
        Duration::from_secs_f64(ms / 1000.0)
    }

    #[test]
    fn a_core_whose_skipped_frames_fit_runs_more_than_one_a_present() {
        let cost = FrameCost {
            skip: ms(4.8),
            draw: ms(5.7),
            seeded: false,
        };
        assert_eq!(frames_in(&cost, ms(11.9), 6), 2);
    }

    #[test]
    fn cheap_frames_run_up_to_the_ceiling() {
        let cost = FrameCost {
            skip: ms(1.2),
            draw: ms(2.0),
            seeded: false,
        };
        assert_eq!(frames_in(&cost, ms(11.9), 6), 6);
    }

    #[test]
    fn a_present_never_plans_past_its_budget() {
        let cost = FrameCost {
            skip: ms(4.8),
            draw: ms(5.7),
            seeded: false,
        };
        for budget in [5.0, 8.0, 11.9, 14.0, 20.0] {
            let n = frames_in(&cost, ms(budget), 6);
            let planned = cost.skip * (n - 1) + cost.draw;
            assert!(
                n == 1 || planned <= ms(budget),
                "{n} frames plan {planned:?} into {budget} ms"
            );
        }
    }

    #[test]
    fn with_no_skipped_frame_yet_the_skip_estimate_follows_the_drawn_one() {
        let mut cost = FrameCost::seed();
        for _ in 0..12 {
            cost.measured(None, ms(3.6));
        }
        assert_eq!(cost.skip, cost.draw);
        assert!(frames_in(&cost, ms(13.6), 6) > 1);
    }

    #[test]
    fn a_slow_frame_raises_its_estimate_at_once_and_a_fast_one_lowers_it_slowly() {
        let mut cost = FrameCost {
            skip: ms(4.0),
            draw: ms(5.0),
            seeded: false,
        };
        cost.measured(Some(ms(9.0)), ms(5.0));
        assert_eq!(cost.skip, ms(9.0));
        cost.measured(Some(ms(1.0)), ms(5.0));
        assert!(cost.skip > ms(6.0) && cost.skip < ms(9.0));
        cost.measured(None, ms(5.0));
        assert!(
            cost.skip <= cost.draw,
            "a skipped frame was costed above a drawn one"
        );
    }

    fn run_window(rate: &mut TickRate, start: Instant, ticks_per_frame: u64) -> Option<f64> {
        let mut scale = None;
        let mut tick = rate.start_tick;
        while scale.is_none() {
            tick += ticks_per_frame;
            scale = rate.served(start + PANEL * (tick - rate.start_tick) as u32, tick);
        }
        scale
    }

    fn near_panel(scale: Option<f64>) -> bool {
        scale.is_some_and(|s| (s - PANEL.as_secs_f64() / PRESENT.as_secs_f64()).abs() < 1e-3)
    }

    #[test]
    fn a_worker_serving_two_ticks_a_frame_still_measures_the_panel() {
        let start = Instant::now();
        let mut rate = TickRate::new(start, 0);
        let scale = run_window(&mut rate, start, 2);
        assert!(near_panel(scale), "measured {scale:?}");
    }

    #[test]
    fn a_pause_before_the_lock_returns_is_not_measured() {
        let start = Instant::now();
        let mut rate = TickRate::new(start, 0);
        rate.served(start + PANEL * 10, 10);
        let back = start + PANEL * 10 + Duration::from_secs(6);
        rate.restart(back, 370);
        let scale = run_window(&mut rate, back, 1);
        assert!(near_panel(scale), "measured {scale:?}");
    }

    #[test]
    fn a_window_with_a_stall_is_dropped() {
        let start = Instant::now();
        let mut rate = TickRate::new(start, 0);
        rate.stalled();
        let first: Vec<_> = (1..=u64::from(RATE_WINDOW))
            .filter_map(|t| rate.served(start + PANEL * t as u32, t))
            .collect();
        assert!(first.is_empty(), "a stalled window gave {first:?}");
        let next = start + PANEL * RATE_WINDOW;
        assert!(near_panel(run_window(&mut rate, next, 1)));
    }

    #[test]
    fn drain_transport_stops_at_the_cap_and_leaves_the_rest_queued() {
        let mut transport = LoopbackLink::default();
        for i in 0..10u8 {
            transport.send(0, &[i]);
        }
        let link = Link::default();

        drain_transport(&mut transport, &link, 4);

        let mut got = Vec::new();
        while let Some(p) = link.take_inbound() {
            got.push(p[0]);
        }
        assert_eq!(
            got,
            vec![0, 1, 2, 3],
            "the cap must stop the drain, not just slow it"
        );
        assert_eq!(
            transport.try_recv(),
            Some(vec![4]),
            "packets past the cap must stay queued in the transport, not be dropped"
        );
    }

    #[test]
    fn drain_transport_moves_everything_under_the_cap() {
        let mut transport = LoopbackLink::default();
        transport.send(0, b"one");
        transport.send(0, b"two");
        let link = Link::default();

        drain_transport(&mut transport, &link, MAX_LINK_PACKETS_PER_PRESENT);

        assert_eq!(link.take_inbound().as_deref(), Some(&b"one"[..]));
        assert_eq!(link.take_inbound().as_deref(), Some(&b"two"[..]));
        assert_eq!(link.take_inbound(), None);
    }

    #[test]
    fn brief_button_tap_between_frames_is_latched_for_one_frame() {
        struct RecordCore {
            seen: Arc<Mutex<Vec<ButtonMask>>>,
        }
        impl RetroCore for RecordCore {
            fn load(&mut self, _rom: &Path) -> Result<(), CoreError> {
                Ok(())
            }
            fn run_frame(&mut self, input: ButtonMask) {
                self.seen.lock().unwrap().push(input);
            }
            fn video_xrgb8888(&self) -> &[u8] {
                &[0; (GBA_W * GBA_H * 4) as usize]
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
                    fps: 30.0,
                    sample_rate: 44_100.0,
                }
            }
        }
        let seen = Arc::new(Mutex::new(Vec::new()));
        let emu = EmuHandle::spawn(
            Box::new(RecordCore { seen: seen.clone() }),
            PathBuf::from("test.p8"),
            Arc::new(Ring::new(1024)),
            None,
            None,
        );
        let until = Instant::now() + Duration::from_secs(2);
        while emu.state() == CoreState::Loading && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        emu.set_driven(true);
        emu.set_speed(Speed::Normal);
        while !emu.locked() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(2));
        }
        // Tap A (press and release) before the next frame runs.
        emu.set_input(ButtonMask(ButtonMask::A));
        emu.set_input(ButtonMask(0));
        emu.tick(PRESENT);
        assert!(emu.wait_frame(Duration::from_secs(1)));
        emu.tick(PRESENT);
        assert!(emu.wait_frame(Duration::from_secs(1)));
        drop(emu);
        let seen = seen.lock().unwrap();
        assert_eq!(seen.as_slice(), &[ButtonMask(ButtonMask::A), ButtonMask(0)]);
    }
}
