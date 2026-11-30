use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::SyncSender;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use slot_ftrace::{self as ft, ev};

use crate::drc::drc_target;

pub fn ring_capacity(sample_rate: u32) -> usize {
    sample_rate as usize * 8 / 60
}

const MAX_WAIT: Duration = Duration::from_millis(50);

/// Where the sound goes to a TV as well, while casting: a copy of each stretch the output plays.
static CAST: Mutex<Option<SyncSender<Vec<i16>>>> = Mutex::new(None);
static CASTING: AtomicBool = AtomicBool::new(false);

/// Starts sending what the output plays to `tap`, or stops with None.
pub fn set_cast_tap(tap: Option<SyncSender<Vec<i16>>>) {
    let mut t = CAST.lock().unwrap_or_else(|e| e.into_inner());
    CASTING.store(tap.is_some(), Ordering::Relaxed);
    *t = tap;
}

/// A copy of `played` for the cast, dropped when its encoder is behind.
fn cast_tap(played: &[i16]) {
    if !CASTING.load(Ordering::Relaxed) {
        return;
    }
    if let Some(tap) = &*CAST.lock().unwrap_or_else(|e| e.into_inner()) {
        let _ = tap.try_send(played.to_vec());
    }
}

/// What is mixed over everything the output plays, at its rate: the music player's, a video's.
pub type MusicTap = Arc<dyn Fn(&mut [i16], u32) + Send + Sync>;
static MUSIC: Mutex<Vec<(&'static str, MusicTap)>> = Mutex::new(Vec::new());
static MUSIC_ON: AtomicBool = AtomicBool::new(false);

/// Starts mixing `tap` into the output as `key`, or stops that key's with None.
pub fn set_music_tap(key: &'static str, tap: Option<MusicTap>) {
    let mut taps = MUSIC.lock().unwrap_or_else(|e| e.into_inner());
    taps.retain(|(k, _)| *k != key);
    taps.extend(tap.map(|t| (key, t)));
    MUSIC_ON.store(!taps.is_empty(), Ordering::Relaxed);
}

fn music_tap(out: &mut [i16], rate: u32) {
    if !MUSIC_ON.load(Ordering::Relaxed) {
        return;
    }
    let taps: Vec<MusicTap> = MUSIC
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .map(|(_, t)| t.clone())
        .collect();
    for tap in taps {
        tap(out, rate);
    }
}

struct Inner {
    buf: Vec<i16>,
    head: usize,
    len: usize,
    /// Overlay sound effect (cart insert/eject, UI click) mixed directly into `fill()` output so
    /// it never inflates `len`, shifts game audio, or perturbs DRC queue tracking.
    sfx: Vec<i16>,
    sfx_pos: usize,
}

pub struct Ring {
    inner: Mutex<Inner>,
    room: Condvar,
    queued: AtomicUsize,
    sfx_queued: AtomicUsize,
    capacity: AtomicUsize,
    rate: AtomicU32,
    muted: AtomicBool,
    idle: AtomicBool,
    overruns: AtomicU64,
    underruns: AtomicU64,
    consuming: AtomicBool,
    opening: AtomicBool,
    priming: AtomicBool,
}

impl Ring {
    pub fn new(capacity_frames: usize) -> Self {
        Ring {
            inner: Mutex::new(Inner {
                buf: vec![0; capacity_frames * 2],
                head: 0,
                len: 0,
                sfx: Vec::new(),
                sfx_pos: 0,
            }),
            room: Condvar::new(),
            queued: AtomicUsize::new(0),
            sfx_queued: AtomicUsize::new(0),
            idle: AtomicBool::new(false),
            capacity: AtomicUsize::new(capacity_frames),
            rate: AtomicU32::new(0),
            muted: AtomicBool::new(false),
            overruns: AtomicU64::new(0),
            underruns: AtomicU64::new(0),
            consuming: AtomicBool::new(true),
            opening: AtomicBool::new(false),
            priming: AtomicBool::new(false),
        }
    }

    pub fn reopen(&self, sample_rate: u32) {
        let frames = ring_capacity(sample_rate);
        let mut i = self.lock();
        i.buf = vec![0; frames * 2];
        i.head = 0;
        i.sfx.clear();
        i.sfx_pos = 0;
        i.len = drc_target(frames) * 2;
        self.queued.store(i.len, Ordering::Relaxed);
        self.sfx_queued.store(0, Ordering::Relaxed);
        self.capacity.store(frames, Ordering::Relaxed);
        self.rate.store(sample_rate, Ordering::Relaxed);
        self.overruns.store(0, Ordering::Relaxed);
        self.underruns.store(0, Ordering::Relaxed);
        self.consuming.store(true, Ordering::Relaxed);
        self.opening.store(false, Ordering::Relaxed);
        self.priming.store(false, Ordering::Relaxed);
    }

    /// Discards stale game audio and pre-fills silence to the DRC target so playback starts or
    /// resumes centered with zero pitch swing, leaving any active UI SFX overlay intact.
    pub fn prime_silence(&self) {
        if self.rate.load(Ordering::Relaxed) == 0 {
            return;
        }
        let mut i = self.lock();
        let cap = i.buf.len();
        if cap == 0 {
            return;
        }
        i.buf.fill(0);
        i.head = 0;
        i.len = drc_target(cap / 2) * 2;
        self.queued.store(i.len, Ordering::Relaxed);
        self.priming.store(false, Ordering::Relaxed);
        if !self.opening.load(Ordering::Relaxed) {
            self.consuming.store(true, Ordering::Relaxed);
        }
    }

    /// Marks whether the audio backend is currently opening its hardware PCM. While opening,
    /// pushes stay non-blocking and keep only the newest `drc_target` frames so a slow codec open
    /// neither stalls emulation nor overflows the queue into a pitch spike.
    pub fn set_opening(&self, opening: bool) {
        self.opening.store(opening, Ordering::Release);
        self.consuming.store(!opening, Ordering::Release);
        if opening {
            self.room.notify_all();
        }
    }

    pub fn is_opening(&self) -> bool {
        self.opening.load(Ordering::Acquire)
    }

    pub fn push(&self, samples: &[i16]) {
        let mut i = self.lock();
        if self.opening.load(Ordering::Acquire) {
            write_recent(&mut i, samples);
            self.queued.store(i.len, Ordering::Relaxed);
            return;
        }
        let lost = write_into(&mut i, samples).len();
        self.queued.store(i.len, Ordering::Relaxed);
        drop(i);
        if lost > 0 && !self.muted() && self.capacity_frames() > 0 {
            let total = self.overruns.fetch_add(lost as u64, Ordering::Relaxed) + lost as u64;
            ft::instant(ev::RING_OVERRUN, lost as i64);
            ft::counter(ev::RING_OVERRUNS, total as i64);
        }
    }

    pub fn push_blocking(&self, samples: &[i16]) {
        if self.opening.load(Ordering::Acquire)
            || self.muted()
            || self.capacity_frames() == 0
            || !self.consuming.load(Ordering::Relaxed)
        {
            self.push(samples);
            return;
        }
        let deadline = Instant::now() + MAX_WAIT;
        let mut rest = samples;
        let mut i = self.lock();
        loop {
            if self.opening.load(Ordering::Acquire) {
                write_recent(&mut i, rest);
                self.queued.store(i.len, Ordering::Relaxed);
                return;
            }
            rest = write_into(&mut i, rest);
            self.queued.store(i.len, Ordering::Relaxed);
            if rest.is_empty() || self.muted() {
                return;
            }
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                self.consuming.store(false, Ordering::Relaxed);
                let lost = rest.len() as u64;
                let total = self.overruns.fetch_add(lost, Ordering::Relaxed) + lost;
                ft::instant(ev::RING_PUSH_TIMEOUT, lost as i64);
                ft::instant(ev::RING_OVERRUN, lost as i64);
                ft::counter(ev::RING_OVERRUNS, total as i64);
                return;
            };
            ft::begin(ev::RING_PUSH_WAIT, (rest.len() / 2) as i64);
            i = self
                .room
                .wait_timeout(i, left)
                .map(|(guard, _)| guard)
                .unwrap_or_else(|e| e.into_inner().0);
            ft::end(ev::RING_PUSH_WAIT, (i.len / 2) as i64);
        }
    }

    pub fn mix(&self, samples: &[i16]) {
        let mut i = self.lock();
        i.sfx.clear();
        i.sfx_pos = 0;
        if i.buf.is_empty() {
            self.sfx_queued.store(0, Ordering::Relaxed);
            return;
        }
        i.sfx.extend_from_slice(samples);
        self.sfx_queued.store(i.sfx.len(), Ordering::Relaxed);
    }

    pub fn fill(&self, out: &mut [i16]) {
        let mut i = self.lock();
        let cap = i.buf.len();
        let holding = self.priming.load(Ordering::Relaxed) && cap > 0 && i.len < cap / 2;
        self.priming.store(holding, Ordering::Relaxed);
        let n = if holding { 0 } else { out.len().min(i.len) };
        if cap > 0 && !holding {
            let first = n.min(cap - i.head);
            out[..first].copy_from_slice(&i.buf[i.head..i.head + first]);
            out[first..n].copy_from_slice(&i.buf[..n - first]);
            i.head = (i.head + n) % cap;
            i.len -= n;
        }
        out[n..].fill(0);
        let sfx_left = i.sfx.len().saturating_sub(i.sfx_pos);
        let m = out.len().min(sfx_left);
        for (o, &s) in out[..m].iter_mut().zip(&i.sfx[i.sfx_pos..i.sfx_pos + m]) {
            *o = o.saturating_add(s);
        }
        i.sfx_pos += m;
        if i.sfx_pos >= i.sfx.len() {
            i.sfx.clear();
            i.sfx_pos = 0;
        }
        self.queued.store(i.len, Ordering::Relaxed);
        self.sfx_queued
            .store(i.sfx.len() - i.sfx_pos, Ordering::Relaxed);
        ft::counter(ev::RING_QUEUED, (i.len / 2) as i64);
        ft::counter(ev::RING_HOLDING, i64::from(holding));
        drop(i);
        if !self.opening.load(Ordering::Acquire) {
            self.consuming.store(true, Ordering::Relaxed);
        }
        self.room.notify_all();
        let short = out.len() - n;
        if short > 0 && !self.muted() && !self.idle.load(Ordering::Relaxed) && cap > 0 {
            let total = self.underruns.fetch_add(short as u64, Ordering::Relaxed) + short as u64;
            ft::instant(ev::RING_UNDERRUN, short as i64);
            ft::counter(ev::RING_UNDERRUNS, total as i64);
            self.priming.store(true, Ordering::Relaxed);
        }
        if self.muted() {
            out.fill(0);
        }
        music_tap(out, self.sample_rate());
        cast_tap(out);
        // The TV plays it instead.
        if CASTING.load(Ordering::Relaxed) {
            out.fill(0);
        }
    }

    /// Game audio backlog in frames, ignoring any overlaid UI SFX. Used by DRC.
    pub fn game_queued_frames(&self) -> usize {
        self.queued.load(Ordering::Relaxed) / 2
    }

    pub fn queued_frames(&self) -> usize {
        let game = self.queued.load(Ordering::Relaxed) / 2;
        let cap = self.capacity.load(Ordering::Relaxed);
        let sfx = (self.sfx_queued.load(Ordering::Relaxed) / 2).min(cap);
        game.max(sfx)
    }

    pub fn capacity_frames(&self) -> usize {
        self.capacity.load(Ordering::Relaxed)
    }

    pub fn overruns(&self) -> u64 {
        self.overruns.load(Ordering::Relaxed)
    }

    pub fn underruns(&self) -> u64 {
        self.underruns.load(Ordering::Relaxed)
    }

    pub fn clear_faults(&self) {
        self.overruns.store(0, Ordering::Relaxed);
        self.underruns.store(0, Ordering::Relaxed);
    }

    pub fn sample_rate(&self) -> u32 {
        self.rate.load(Ordering::Relaxed)
    }

    pub fn set_idle(&self, idle: bool) {
        self.idle.store(idle, Ordering::Relaxed);
    }

    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Relaxed);
        self.room.notify_all();
    }

    pub fn muted(&self) -> bool {
        self.muted.load(Ordering::Relaxed)
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// Appends `samples` while keeping at most `drc_target` frames (dropping oldest excess) so a slow
/// hardware PCM open leaves the ring centered on the newest audio.
fn write_recent(i: &mut Inner, samples: &[i16]) {
    let cap = i.buf.len();
    if cap == 0 {
        return;
    }
    let target = (drc_target(cap / 2) * 2).min(cap);
    if target == 0 {
        i.head = 0;
        i.len = 0;
        return;
    }
    if samples.len() >= target {
        let tail = &samples[samples.len() - target..];
        i.buf[..target].copy_from_slice(tail);
        i.head = 0;
        i.len = target;
        return;
    }
    if i.len + samples.len() > target {
        let drop = i.len + samples.len() - target;
        i.head = (i.head + drop) % cap;
        i.len -= drop;
    }
    let _ = write_into(i, samples);
}

fn write_into<'a>(i: &mut Inner, samples: &'a [i16]) -> &'a [i16] {
    let cap = i.buf.len();
    if cap == 0 {
        return samples;
    }
    let n = samples.len().min(cap - i.len);
    let start = (i.head + i.len) % cap;
    let first = n.min(cap - start);
    i.buf[start..start + first].copy_from_slice(&samples[..first]);
    i.buf[..n - first].copy_from_slice(&samples[first..n]);
    i.len += n;
    &samples[n..]
}
