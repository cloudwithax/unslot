use std::ffi::{c_char, c_int, c_uint, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use libloading::Library;
use slot_ftrace::{self as ft, ev};

use super::pacer::Pacer;
use super::ring::Ring;
use super::silence::Silence;
use super::sink::{AudioError, AudioSink};
use super::usb::present_usb_card;

const SND_PCM_STREAM_PLAYBACK: c_int = 0;
const SND_PCM_FORMAT_S16_LE: c_int = 2;
const SND_PCM_ACCESS_RW_INTERLEAVED: c_int = 3;
const CHANNELS: c_uint = 2;

const LATENCY_US: c_uint = 40_000;

const PERIOD_FRAMES: usize = 512;

const RELEASE_AFTER: Duration = Duration::from_secs(3);

const DEVICES: [&str; 4] = ["plug:default", "default", "plughw:0,0", "hw:0,0"];

const USB_CHECK_EVERY: Duration = Duration::from_secs(1);

/// A device to try before the built-in ones: Bluetooth headphones, while they are connected.
static ROUTE: Mutex<Option<String>> = Mutex::new(None);
/// Bumped each time the route changes, so the output thread knows to reopen.
static ROUTE_CHANGES: AtomicU64 = AtomicU64::new(0);

/// Sends the sound to `device` first, or back to the built-in output with None. The output
/// thread lets go of what it has and opens the new one with the next sound it plays.
pub fn set_route(device: Option<String>) {
    let mut route = ROUTE.lock().unwrap_or_else(|e| e.into_inner());
    if *route != device {
        eprintln!(
            "slot: audio route {}",
            device.as_deref().unwrap_or("built in")
        );
        *route = device;
        ROUTE_CHANGES.fetch_add(1, Ordering::Relaxed);
    }
}

/// Releases any open ALSA PCM before entering hardware S3 suspend; the audio thread reopens it
/// automatically on the next sound after resume.
pub fn release_for_suspend() {
    ROUTE_CHANGES.fetch_add(1, Ordering::Relaxed);
}

/// The H700's HDMI sound card, tried before the speaker while the picture is on a TV.
const HDMI_DEVICES: [&str; 2] = ["plughw:CARD=ahubhdmi,DEV=0", "plughw:ahubhdmi"];

static HDMI: AtomicBool = AtomicBool::new(false);

/// Sends the sound to the TV with the picture. Set once, before the sound is first opened; unlike
/// the Bluetooth route, headphones coming and going leave it alone.
pub fn set_hdmi(on: bool) {
    HDMI.store(on, Ordering::Relaxed);
}

static TV_SOUND: AtomicBool = AtomicBool::new(true);

/// Whether the sound goes to the TV at all while the picture is on one. Off, it stays on the
/// speaker or headphones, for a screen with no speakers.
pub fn set_tv_sound(on: bool) {
    if TV_SOUND.swap(on, Ordering::Relaxed) != on && HDMI.load(Ordering::Relaxed) {
        ROUTE_CHANGES.fetch_add(1, Ordering::Relaxed);
    }
}

/// Bluetooth headphones, then a USB audio card, then the TV, then the built-in output.
fn devices(usb: Option<u32>) -> Vec<String> {
    let route = ROUTE.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let hdmi = if HDMI.load(Ordering::Relaxed) && TV_SOUND.load(Ordering::Relaxed) {
        &HDMI_DEVICES[..]
    } else {
        &[]
    };
    let rest: Vec<&str> = hdmi.iter().chain(&DEVICES).copied().collect();
    route
        .into_iter()
        .chain(super::usb::devices(usb, &rest))
        .collect()
}

type PcmOpen = unsafe extern "C" fn(*mut *mut c_void, *const c_char, c_int, c_int) -> c_int;
type PcmSetParams =
    unsafe extern "C" fn(*mut c_void, c_int, c_int, c_uint, c_uint, c_int, c_uint) -> c_int;
type PcmWritei = unsafe extern "C" fn(*mut c_void, *const c_void, u64) -> i64;
type PcmRecover = unsafe extern "C" fn(*mut c_void, c_int, c_int) -> c_int;
type PcmDrop = unsafe extern "C" fn(*mut c_void) -> c_int;
type PcmClose = unsafe extern "C" fn(*mut c_void) -> c_int;
type StrError = unsafe extern "C" fn(c_int) -> *const c_char;
type PcmDelay = unsafe extern "C" fn(*mut c_void, *mut std::ffi::c_long) -> c_int;

struct Alsa {
    open: PcmOpen,
    set_params: PcmSetParams,
    writei: PcmWritei,
    recover: PcmRecover,
    drop: PcmDrop,
    close: PcmClose,
    strerror: StrError,
    /// For the trace only, so a library without it still plays.
    delay: Option<PcmDelay>,
    _lib: Library,
}

impl Alsa {
    fn load() -> Result<Self, AudioError> {
        let lib = unsafe { Library::new("libasound.so.2") }
            .or_else(|_| unsafe { Library::new("libasound.so") })
            .map_err(|e| AudioError::Device(format!("libasound: {e}")))?;
        macro_rules! get {
            ($name:literal) => {
                *lib.get(concat!($name, "\0").as_bytes())
                    .map_err(|e| AudioError::Device(format!("{}: {e}", $name)))?
            };
        }
        unsafe {
            Ok(Alsa {
                open: get!("snd_pcm_open"),
                set_params: get!("snd_pcm_set_params"),
                writei: get!("snd_pcm_writei"),
                recover: get!("snd_pcm_recover"),
                drop: get!("snd_pcm_drop"),
                close: get!("snd_pcm_close"),
                strerror: get!("snd_strerror"),
                delay: lib.get::<PcmDelay>(b"snd_pcm_delay\0").ok().map(|f| *f),
                _lib: lib,
            })
        }
    }

    fn message(&self, err: c_int) -> String {
        let text = unsafe { (self.strerror)(err) };
        match text.is_null() {
            true => format!("error {err}"),
            false => unsafe { CStr::from_ptr(text) }
                .to_string_lossy()
                .into_owned(),
        }
    }

    fn open_pcm(&self, rate: u32, usb: Option<u32>) -> Result<*mut c_void, AudioError> {
        let mut last = AudioError::NoDevice;
        for name in devices(usb) {
            let Ok(cname) = CString::new(name.as_str()) else {
                continue;
            };
            let mut pcm: *mut c_void = std::ptr::null_mut();
            let err = unsafe { (self.open)(&mut pcm, cname.as_ptr(), SND_PCM_STREAM_PLAYBACK, 0) };
            if err < 0 || pcm.is_null() {
                last = AudioError::Device(format!("{name}: {}", self.message(err)));
                continue;
            }
            let err = unsafe {
                (self.set_params)(
                    pcm,
                    SND_PCM_FORMAT_S16_LE,
                    SND_PCM_ACCESS_RW_INTERLEAVED,
                    CHANNELS,
                    rate,
                    1,
                    LATENCY_US,
                )
            };
            if err < 0 {
                unsafe { (self.close)(pcm) };
                last = AudioError::Config(format!("{name}: {}", self.message(err)));
                continue;
            }
            eprintln!("slot: audio {name} at {rate} Hz");
            return Ok(pcm);
        }
        Err(last)
    }
}

pub struct AlsaSink {
    ring: Arc<Ring>,
    /// Whether headphones are in: closing the device then leaves them buzzing.
    held: Arc<AtomicBool>,
    device: Option<Device>,
}

struct Device {
    stop: Arc<AtomicBool>,
    join: JoinHandle<()>,
}

impl AlsaSink {
    pub fn new() -> Self {
        AlsaSink {
            ring: Arc::new(Ring::new(0)),
            held: Arc::new(AtomicBool::new(false)),
            device: None,
        }
    }
}

impl Default for AlsaSink {
    fn default() -> Self {
        AlsaSink::new()
    }
}

impl Drop for AlsaSink {
    fn drop(&mut self) {
        self.close();
    }
}

impl AudioSink for AlsaSink {
    fn open(&mut self, sample_rate: u32) -> Result<(), AudioError> {
        self.close();
        let ring = self.ring.clone();
        let stop = Arc::new(AtomicBool::new(false));
        let flag = stop.clone();
        let held = self.held.clone();
        let (ready_tx, ready_rx) = mpsc::channel();
        let join = std::thread::Builder::new()
            .name("slot-audio".into())
            .spawn(move || match play(&ring, sample_rate) {
                Ok(mut device) => {
                    let _ = ready_tx.send(Ok(()));
                    device.run(&ring, &flag, &held);
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            })
            .map_err(|e| AudioError::Device(e.to_string()))?;
        match ready_rx.recv() {
            Ok(Ok(())) => {
                self.device = Some(Device { stop, join });
                Ok(())
            }
            Ok(Err(e)) => {
                let _ = join.join();
                Err(e)
            }
            Err(_) => {
                let _ = join.join();
                Err(AudioError::Device("output thread stopped".into()))
            }
        }
    }

    fn ring(&self) -> Arc<Ring> {
        self.ring.clone()
    }

    fn close(&mut self) {
        if let Some(d) = self.device.take() {
            d.stop.store(true, Ordering::Relaxed);
            let _ = d.join.join();
        }
    }

    fn hold_open(&self, held: bool) {
        self.held.store(held, Ordering::Relaxed);
    }
}

struct Playback {
    alsa: Alsa,
    pcm: Option<*mut c_void>,
    rate: u32,
    failing: bool,
    route: u64,
    usb: Option<u32>,
}

fn play(ring: &Arc<Ring>, sample_rate: u32) -> Result<Playback, AudioError> {
    let alsa = Alsa::load()?;
    ring.reopen(sample_rate);
    // Opened at the first sound, so BaseOS's startup sound plays out first.
    Ok(Playback {
        alsa,
        pcm: None,
        rate: sample_rate,
        failing: false,
        route: ROUTE_CHANGES.load(Ordering::Relaxed),
        usb: present_usb_card(),
    })
}

impl Playback {
    fn run(&mut self, ring: &Ring, stop: &AtomicBool, held: &AtomicBool) {
        let mut buf = vec![0i16; PERIOD_FRAMES * CHANNELS as usize];
        let span = Duration::from_secs_f64(PERIOD_FRAMES as f64 / self.rate as f64);
        let mut silence = Silence::quiet(RELEASE_AFTER);
        let mut pace = Pacer::new(span);
        let mut usb_checked = Instant::now();
        while !stop.load(Ordering::Relaxed) {
            let filled = ft::span(ev::AUDIO_FILL, 0);
            ring.fill(&mut buf);
            drop(filled);
            let route = ROUTE_CHANGES.load(Ordering::Relaxed);
            if route != self.route {
                self.route = route;
                self.release();
            }
            if usb_checked.elapsed() >= USB_CHECK_EVERY {
                usb_checked = Instant::now();
                let usb = present_usb_card();
                if usb != self.usb {
                    match usb {
                        Some(n) => eprintln!("slot: audio moved to USB audio card {n}"),
                        None => eprintln!("slot: audio moved off USB audio"),
                    }
                    self.usb = usb;
                    self.release();
                    self.failing = false;
                }
            }
            let hold = silence.hear(&buf, span);
            match (self.pcm, hold) {
                (Some(_), false) if !held.load(Ordering::Relaxed) => {
                    self.release();
                    eprintln!("slot: audio released after silence");
                }
                (None, true) => {
                    ring.set_opening(true);
                    let opened = self.alsa.open_pcm(self.rate, self.usb);
                    match opened {
                        Ok(pcm) => {
                            eprintln!("slot: audio reopened at {:.1} ms", crate::boot_time::ms());
                            self.pcm = Some(pcm);
                            self.failing = false;
                            pace.reset();
                            ring.set_opening(false);
                            // If a game kept pushing fresh audio during a slow codec open, pull a
                            // live period instead of playing a 250 ms-old fragment first.
                            if ring.game_queued_frames()
                                >= crate::drc::drc_target(ring.capacity_frames())
                            {
                                ring.fill(&mut buf);
                            }
                        }
                        Err(e) => {
                            ring.set_opening(false);
                            if !self.failing {
                                eprintln!("slot: audio: {e}, retrying");
                                self.failing = true;
                            }
                        }
                    }
                }
                _ => {}
            }
            match self.pcm {
                Some(pcm) => {
                    // Keep the queue at its target. The device behind `plug:default` can be a dmix
                    // ring several periods deep, which takes a write at once, so the thread would
                    // drain the queue to nothing between its blocks and the core's rate control
                    // would quicken the sound to refill it. Each write is given its own period's
                    // time instead, so the queue is drawn from at the rate it is filled; a device
                    // running slower holds the thread at its own rate when a write blocks.
                    let _s = ft::span(ev::AUDIO_NO_PCM_SLEEP, 0);
                    std::thread::sleep(pace.wait(Instant::now()));
                    ft::begin(ev::AUDIO_WRITE, PERIOD_FRAMES as i64);
                    let wrote = self.write(pcm, &buf);
                    ft::end(ev::AUDIO_WRITE, i64::from(wrote));
                    if !wrote {
                        // A USB card pulled out mid-sound; the next check moves off it.
                        if self.usb.is_none() {
                            return;
                        }
                        self.release();
                        continue;
                    }
                    if let (true, Some(delay)) = (ft::enabled(), self.alsa.delay) {
                        let mut frames: std::ffi::c_long = 0;
                        // SAFETY: pcm is open and frames is a valid out-pointer.
                        if unsafe { delay(pcm, &mut frames) } == 0 {
                            ft::counter(ev::AUDIO_DEVICE_DELAY, frames as i64);
                        }
                    }
                }
                None => {
                    let _s = ft::span(ev::AUDIO_NO_PCM_SLEEP, 0);
                    std::thread::sleep(pace.wait(Instant::now()))
                }
            }
        }
    }

    fn write(&self, pcm: *mut c_void, buf: &[i16]) -> bool {
        let mut written = 0;
        while written < PERIOD_FRAMES {
            let at = written * CHANNELS as usize;
            let frames = unsafe {
                (self.alsa.writei)(
                    pcm,
                    buf[at..].as_ptr() as *const c_void,
                    (PERIOD_FRAMES - written) as u64,
                )
            };
            if frames < 0 {
                ft::instant(ev::AUDIO_XRUN, frames);
                let err = unsafe { (self.alsa.recover)(pcm, frames as c_int, 1) };
                if err < 0 {
                    eprintln!("slot: audio: {}", self.alsa.message(err));
                    return false;
                }
                continue;
            }
            written += frames as usize;
        }
        true
    }

    fn release(&mut self) {
        if let Some(pcm) = self.pcm.take() {
            unsafe {
                (self.alsa.drop)(pcm);
                (self.alsa.close)(pcm);
            }
        }
    }
}

impl Drop for Playback {
    fn drop(&mut self) {
        self.release();
    }
}
