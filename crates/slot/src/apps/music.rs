//! The music player: a thread that decodes the queue a track at a time and a buffer the audio
//! output mixes in over everything else, so it plays on with its page closed. It holds while a
//! game is running.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardTagKey};
use symphonia::core::probe::Hint;

use slot_ui::Cover;

use super::files::Kind;
use super::music_store::{self, Scrobble};

/// Your music, on the card.
pub const DIR: &str = "Music";

/// A quarter of a second, decoded ahead.
const AHEAD_FRAMES: usize = 12_000;

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn next(self) -> RepeatMode {
        match self {
            RepeatMode::Off => RepeatMode::All,
            RepeatMode::All => RepeatMode::One,
            RepeatMode::One => RepeatMode::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            RepeatMode::Off => "Off",
            RepeatMode::All => "All",
            RepeatMode::One => "One",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MusicView {
    pub queue: Vec<PathBuf>,
    /// The track playing, or paused.
    pub at: Option<usize>,
    pub paused: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,
    /// How far into the track, in seconds.
    pub secs: u32,
    /// How long the track is, in seconds, when the file says.
    pub total: Option<u32>,
    /// What the track calls itself, from its tags or its file name.
    pub title: String,
    /// Its artist and album, from its tags.
    pub artist: String,
    /// Its cover, embedded or a picture beside it.
    pub cover: Option<Cover>,
    pub error: Option<String>,
    /// Bumped whenever a track is scrobbled so the UI can refresh Stats.
    pub scrobble_gen: u64,
}

impl MusicView {
    pub fn playing(&self) -> Option<&Path> {
        Some(self.queue.get(self.at?)?.as_path())
    }
}

enum Cmd {
    Play(Vec<PathBuf>, usize),
    PlayShuffled(Vec<PathBuf>),
    Skip(isize),
    SetShuffle(bool),
    SetRepeat(RepeatMode),
    PlayNext(Vec<PathBuf>),
    Enqueue(Vec<PathBuf>),
    Stop,
}

struct Shared {
    buf: Mutex<VecDeque<i16>>,
    room: Condvar,
    paused: AtomicBool,
    /// Held while a game runs.
    held: AtomicBool,
    volume: AtomicU8,
    rate: AtomicU32,
    shuffle: AtomicBool,
    repeat: AtomicU8,
    scrobble_gen: AtomicU64,
}

pub struct Music {
    cmds: Sender<Cmd>,
    view: Arc<Mutex<MusicView>>,
    shared: Arc<Shared>,
}

fn encode_repeat(r: RepeatMode) -> u8 {
    match r {
        RepeatMode::Off => 0,
        RepeatMode::All => 1,
        RepeatMode::One => 2,
    }
}

fn decode_repeat(v: u8) -> RepeatMode {
    match v {
        1 => RepeatMode::All,
        2 => RepeatMode::One,
        _ => RepeatMode::Off,
    }
}

impl Music {
    pub fn spawn(root: PathBuf) -> Music {
        let shared = Arc::new(Shared {
            buf: Mutex::new(VecDeque::new()),
            room: Condvar::new(),
            paused: AtomicBool::new(false),
            held: AtomicBool::new(false),
            volume: AtomicU8::new(100),
            rate: AtomicU32::new(crate::audio::OUTPUT_HZ),
            shuffle: AtomicBool::new(false),
            repeat: AtomicU8::new(0),
            scrobble_gen: AtomicU64::new(0),
        });
        let tap = shared.clone();
        crate::audio::set_music_tap(
            "music",
            Some(Arc::new(move |out: &mut [i16], rate| mix(&tap, out, rate))),
        );
        let (cmds, rx) = channel();
        let view = Arc::new(Mutex::new(MusicView::default()));
        let (v, s) = (view.clone(), shared.clone());
        let spawned = std::thread::Builder::new()
            .name("slot-music".into())
            .spawn(move || work(root, rx, &v, &s));
        if let Err(e) = spawned {
            eprintln!("slot: music: {e}");
        }
        Music { cmds, view, shared }
    }

    pub fn view(&self) -> MusicView {
        let mut view = self.view.lock().unwrap_or_else(|e| e.into_inner()).clone();
        view.paused = self.shared.paused.load(Ordering::Relaxed);
        view.shuffle = self.shared.shuffle.load(Ordering::Relaxed);
        view.repeat = decode_repeat(self.shared.repeat.load(Ordering::Relaxed));
        view.scrobble_gen = self.shared.scrobble_gen.load(Ordering::Relaxed);
        view
    }

    pub fn is_playing(&self) -> bool {
        !self.shared.paused.load(Ordering::Relaxed)
            && !self.shared.held.load(Ordering::Relaxed)
            && self
                .view
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .at
                .is_some()
    }

    pub fn play(&self, queue: Vec<PathBuf>, at: usize) {
        self.shared.paused.store(false, Ordering::Relaxed);
        let _ = self.cmds.send(Cmd::Play(queue, at));
        self.shared.room.notify_all();
    }

    pub fn play_shuffled(&self, queue: Vec<PathBuf>) {
        self.shared.paused.store(false, Ordering::Relaxed);
        self.shared.shuffle.store(true, Ordering::Relaxed);
        let _ = self.cmds.send(Cmd::PlayShuffled(queue));
        self.shared.room.notify_all();
    }

    pub fn toggle_shuffle(&self) -> bool {
        let next = !self.shared.shuffle.load(Ordering::Relaxed);
        self.shared.shuffle.store(next, Ordering::Relaxed);
        let _ = self.cmds.send(Cmd::SetShuffle(next));
        self.shared.room.notify_all();
        next
    }

    pub fn cycle_repeat(&self) -> RepeatMode {
        let next = decode_repeat(self.shared.repeat.load(Ordering::Relaxed)).next();
        self.shared
            .repeat
            .store(encode_repeat(next), Ordering::Relaxed);
        let _ = self.cmds.send(Cmd::SetRepeat(next));
        next
    }

    pub fn play_next(&self, tracks: Vec<PathBuf>) {
        if tracks.is_empty() {
            return;
        }
        let _ = self.cmds.send(Cmd::PlayNext(tracks));
        self.shared.room.notify_all();
    }

    pub fn enqueue(&self, tracks: Vec<PathBuf>) {
        if tracks.is_empty() {
            return;
        }
        let _ = self.cmds.send(Cmd::Enqueue(tracks));
        self.shared.room.notify_all();
    }

    pub fn toggle(&self) {
        let paused = self.shared.paused.load(Ordering::Relaxed);
        self.shared.paused.store(!paused, Ordering::Relaxed);
        self.shared.room.notify_all();
    }

    pub fn skip(&self, by: isize) {
        let _ = self.cmds.send(Cmd::Skip(by));
        self.shared.room.notify_all();
    }

    pub fn stop(&self) {
        let _ = self.cmds.send(Cmd::Stop);
        self.shared.room.notify_all();
    }

    pub fn set_held(&self, held: bool) {
        self.shared.held.store(held, Ordering::Relaxed);
    }

    pub fn set_volume(&self, volume: u8) {
        self.shared.volume.store(volume, Ordering::Relaxed);
    }
}

impl Drop for Music {
    fn drop(&mut self) {
        crate::audio::set_music_tap("music", None);
        let _ = self.cmds.send(Cmd::Stop);
    }
}

/// Every track under `dir`, through its folders, in path order.
pub fn tracks(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut dirs = vec![dir.to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in super::files::list(&d, Some(&[Kind::Audio])) {
            match e.kind {
                Kind::Folder => dirs.push(e.path),
                _ => out.push(e.path),
            }
        }
    }
    out.sort_by_key(|p| p.to_string_lossy().to_lowercase());
    out
}

fn mix(shared: &Shared, out: &mut [i16], rate: u32) {
    if rate > 0 {
        shared.rate.store(rate, Ordering::Relaxed);
    }
    if shared.paused.load(Ordering::Relaxed) || shared.held.load(Ordering::Relaxed) {
        return;
    }
    let gain = crate::audio::volume::gain(shared.volume.load(Ordering::Relaxed));
    let mut buf = shared.buf.lock().unwrap_or_else(|e| e.into_inner());
    for s in out.iter_mut() {
        let Some(m) = buf.pop_front() else {
            break;
        };
        *s = s.saturating_add((m as f32 * gain) as i16);
    }
    drop(buf);
    shared.room.notify_all();
}

/// What the thread is to do once a track stops: carry on to the next, or what it was told.
enum After {
    Next,
    Told(Cmd),
    Gone,
}

/// Live queue state owned by the playback worker thread so shuffle, repeat, and queue edits
/// happen without interrupting the track currently playing.
struct QueueState {
    order: Vec<PathBuf>,
    queue: Vec<PathBuf>,
    at: usize,
    shuffle: bool,
    repeat: RepeatMode,
    rng: u64,
}

impl QueueState {
    fn new() -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9e37_79b9_7f4a_7c15);
        QueueState {
            order: Vec::new(),
            queue: Vec::new(),
            at: 0,
            shuffle: false,
            repeat: RepeatMode::Off,
            rng: seed ^ 0x517c_c1b7_2722_0a95,
        }
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng;
        if x == 0 {
            x = 0x9e37_79b9_7f4a_7c15;
        }
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        x
    }

    fn shuffle_slice(&mut self, slice: &mut [PathBuf]) {
        for i in (1..slice.len()).rev() {
            let j = (self.next_rand() as usize) % (i + 1);
            slice.swap(i, j);
        }
    }

    /// Loads `tracks` starting at `index`, honouring the current shuffle flag.
    fn load(&mut self, tracks: Vec<PathBuf>, index: usize) {
        self.order = tracks;
        if self.order.is_empty() {
            self.queue.clear();
            self.at = 0;
            return;
        }
        let index = index.min(self.order.len() - 1);
        if self.shuffle {
            let mut q = self.order.clone();
            let current = q.remove(index);
            self.shuffle_slice(&mut q);
            q.insert(0, current);
            self.queue = q;
            self.at = 0;
        } else {
            self.queue = self.order.clone();
            self.at = index;
        }
    }

    /// Loads `tracks` in a fresh shuffled order.
    fn load_shuffled(&mut self, tracks: Vec<PathBuf>) {
        self.shuffle = true;
        self.order = tracks;
        let mut q = self.order.clone();
        self.shuffle_slice(&mut q);
        self.queue = q;
        self.at = 0;
    }

    /// Toggles shuffle while keeping the currently playing track seamlessly in place.
    fn set_shuffle(&mut self, on: bool) {
        if self.shuffle == on {
            return;
        }
        self.shuffle = on;
        if self.queue.is_empty() {
            return;
        }
        let current = self.queue.get(self.at).cloned();
        if on {
            let mut rest = self.order.clone();
            if let Some(cur) = &current {
                if let Some(pos) = rest.iter().position(|p| p == cur) {
                    rest.remove(pos);
                }
                self.shuffle_slice(&mut rest);
                rest.insert(0, cur.clone());
                self.queue = rest;
                self.at = 0;
            } else {
                self.shuffle_slice(&mut rest);
                self.queue = rest;
                self.at = 0;
            }
        } else {
            self.queue = self.order.clone();
            self.at = current
                .as_ref()
                .and_then(|cur| self.queue.iter().position(|p| p == cur))
                .unwrap_or(0);
        }
    }

    fn play_next(&mut self, tracks: Vec<PathBuf>) {
        if tracks.is_empty() {
            return;
        }
        let pos = (self.at + 1).min(self.queue.len());
        self.queue.splice(pos..pos, tracks.iter().cloned());
        if !self.shuffle {
            self.order = self.queue.clone();
        } else {
            self.order.extend(tracks);
        }
    }

    fn enqueue(&mut self, tracks: Vec<PathBuf>) {
        if tracks.is_empty() {
            return;
        }
        self.queue.extend(tracks.iter().cloned());
        self.order.extend(tracks);
    }

    fn advance(&mut self) -> bool {
        if self.queue.is_empty() {
            return false;
        }
        match self.repeat {
            RepeatMode::One => true,
            RepeatMode::All => {
                self.at = (self.at + 1) % self.queue.len();
                true
            }
            RepeatMode::Off => {
                self.at += 1;
                self.at < self.queue.len()
            }
        }
    }

    fn skip(&mut self, by: isize) -> bool {
        if self.queue.is_empty() {
            return false;
        }
        let n = self.queue.len() as isize;
        let next = self.at as isize + by;
        if self.repeat == RepeatMode::All {
            self.at = next.rem_euclid(n) as usize;
            true
        } else if next < 0 {
            self.at = 0;
            true
        } else if next >= n {
            self.at = self.queue.len();
            false
        } else {
            self.at = next as usize;
            true
        }
    }
}

fn sync_queue(view: &Mutex<MusicView>, q: &QueueState) {
    let mut v = view.lock().unwrap_or_else(|e| e.into_inner());
    v.queue = q.queue.clone();
    if v.at.is_some() {
        v.at = (q.at < q.queue.len()).then_some(q.at);
    }
}

fn work(root: PathBuf, rx: Receiver<Cmd>, view: &Mutex<MusicView>, shared: &Shared) {
    let set = |f: &dyn Fn(&mut MusicView)| f(&mut view.lock().unwrap_or_else(|e| e.into_inner()));
    let mut q = QueueState::new();
    let mut next = match rx.recv() {
        Ok(cmd) => Some(cmd),
        Err(_) => return,
    };
    loop {
        let cmd = match next.take() {
            Some(cmd) => cmd,
            None => match rx.recv() {
                Ok(cmd) => cmd,
                Err(_) => return,
            },
        };
        match cmd {
            Cmd::Play(queue, at) => {
                q.shuffle = shared.shuffle.load(Ordering::Relaxed);
                q.repeat = decode_repeat(shared.repeat.load(Ordering::Relaxed));
                q.load(queue, at);
            }
            Cmd::PlayShuffled(queue) => {
                q.repeat = decode_repeat(shared.repeat.load(Ordering::Relaxed));
                q.load_shuffled(queue);
            }
            Cmd::Skip(by) => {
                if view.lock().unwrap_or_else(|e| e.into_inner()).at.is_none() {
                    continue;
                }
                if !q.skip(by) {
                    shared.buf.lock().unwrap_or_else(|e| e.into_inner()).clear();
                    set(&clear_track);
                    continue;
                }
            }
            Cmd::SetShuffle(on) => {
                q.set_shuffle(on);
                sync_queue(view, &q);
                continue;
            }
            Cmd::SetRepeat(r) => {
                q.repeat = r;
                continue;
            }
            Cmd::PlayNext(tracks) => {
                if q.queue.is_empty() {
                    q.load(tracks, 0);
                } else {
                    q.play_next(tracks);
                    sync_queue(view, &q);
                    continue;
                }
            }
            Cmd::Enqueue(tracks) => {
                if q.queue.is_empty() {
                    q.load(tracks, 0);
                } else {
                    q.enqueue(tracks);
                    sync_queue(view, &q);
                    continue;
                }
            }
            Cmd::Stop => {
                shared.buf.lock().unwrap_or_else(|e| e.into_inner()).clear();
                q.queue.clear();
                q.order.clear();
                q.at = 0;
                set(&|v| {
                    v.queue.clear();
                    clear_track(v);
                });
                continue;
            }
        };
        shared.buf.lock().unwrap_or_else(|e| e.into_inner()).clear();
        set(&|v| {
            v.queue = q.queue.clone();
            v.error = None;
        });
        loop {
            let Some(track) = q.queue.get(q.at).cloned() else {
                set(&clear_track);
                break;
            };
            let fallback_title = name(&track);
            let fallback_cover = folder_cover(&track);
            set(&|v| {
                v.at = Some(q.at);
                v.secs = 0;
                v.total = None;
                v.title = fallback_title.clone();
                v.artist.clear();
                v.cover = fallback_cover.clone();
            });
            match play(&root, &track, &rx, view, shared, &mut q) {
                Ok(After::Next) => {
                    if !q.advance() {
                        set(&clear_track);
                        break;
                    }
                }
                Ok(After::Told(cmd)) => {
                    next = Some(cmd);
                    break;
                }
                Ok(After::Gone) => return,
                Err(e) => {
                    eprintln!("slot: music: {}: {e}", track.display());
                    set(&|v| v.error = Some(format!("{} will not play", name(&track))));
                    if !q.advance() {
                        set(&clear_track);
                        break;
                    }
                }
            }
        }
    }
}

pub fn name(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

/// The album a track is from, as the folder it is in names it; none for one loose in `Music`.
pub fn album(root: &Path, path: &Path) -> String {
    match path.parent() {
        Some(dir) if dir != root.join(DIR) => dir
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default(),
        _ => String::new(),
    }
}

fn clear_track(v: &mut MusicView) {
    v.at = None;
    v.secs = 0;
    v.total = None;
    v.title.clear();
    v.artist.clear();
    v.cover = None;
}

struct TrackMeta {
    title: String,
    artist_name: String,
    album_name: String,
    artist_display: String,
    cover: Option<Cover>,
}

/// Reads a track's title, artist/album and cover art from its tags, falling back to its file
/// name and a cover picture beside it.
fn read_meta(
    root: &Path,
    path: &Path,
    probed: Option<&MetadataRevision>,
    format: Option<&MetadataRevision>,
) -> TrackMeta {
    let mut title = None;
    let mut artist = None;
    let mut album_artist = None;
    let mut album_tag = None;
    let mut art = None;
    for rev in [format, probed].into_iter().flatten() {
        for tag in rev.tags() {
            let val = tag.value.to_string();
            let val = val.trim();
            if val.is_empty() {
                continue;
            }
            match tag.std_key {
                Some(StandardTagKey::TrackTitle) if title.is_none() => {
                    title = Some(val.to_string())
                }
                Some(StandardTagKey::Artist) if artist.is_none() => artist = Some(val.to_string()),
                Some(StandardTagKey::AlbumArtist) if album_artist.is_none() => {
                    album_artist = Some(val.to_string())
                }
                Some(StandardTagKey::Album) if album_tag.is_none() => {
                    album_tag = Some(val.to_string())
                }
                _ => {}
            }
        }
        if art.is_none() {
            if let Some(vis) = rev.visuals().iter().find(|v| !v.data.is_empty()) {
                art = Some(Cover::Bytes(Arc::new(vis.data.to_vec())));
            }
        }
    }
    let title = title.unwrap_or_else(|| name(path));
    let by = artist.or(album_artist);
    let artist_display = match (&by, &album_tag) {
        (Some(a), Some(b)) => format!("{a} · {b}"),
        (Some(a), None) => a.clone(),
        (None, Some(b)) => b.clone(),
        (None, None) => String::new(),
    };
    let artist_name = by.unwrap_or_default();
    let album_name = album_tag.unwrap_or_else(|| album(root, path));
    let cover = art.or_else(|| folder_cover(path));
    TrackMeta {
        title,
        artist_name,
        album_name,
        artist_display,
        cover,
    }
}

/// Last.fm-style scrobble threshold: half the track or 4 minutes, whichever comes first
/// (30s when duration is unknown).
fn scrobble_threshold(total: Option<u32>) -> u32 {
    match total {
        Some(t) => (t / 2).clamp(1, 240),
        None => 30,
    }
}

/// A cover picture sitting beside a track in its folder.
fn folder_cover(path: &Path) -> Option<Cover> {
    const NAMES: &[&str] = &[
        "cover.jpg",
        "cover.jpeg",
        "cover.png",
        "folder.jpg",
        "folder.jpeg",
        "folder.png",
        "front.jpg",
        "front.jpeg",
        "front.png",
    ];
    let dir = path.parent()?;
    let entries: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .collect();
    for want in NAMES {
        if let Some(hit) = entries.iter().find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.eq_ignore_ascii_case(want))
        }) {
            return Some(Cover::File(hit.clone()));
        }
    }
    None
}

/// Handles non-interrupting queue commands inline while a track is decoding.
fn handle_live_cmd(cmd: Cmd, view: &Mutex<MusicView>, q: &mut QueueState) -> Option<Cmd> {
    match cmd {
        Cmd::SetShuffle(on) => {
            q.set_shuffle(on);
            sync_queue(view, q);
            None
        }
        Cmd::SetRepeat(r) => {
            q.repeat = r;
            None
        }
        Cmd::PlayNext(tracks) => {
            q.play_next(tracks);
            sync_queue(view, q);
            None
        }
        Cmd::Enqueue(tracks) => {
            q.enqueue(tracks);
            sync_queue(view, q);
            None
        }
        other => Some(other),
    }
}

/// Decodes one track into the buffer, at the output's rate.
fn play(
    root: &Path,
    path: &Path,
    rx: &Receiver<Cmd>,
    view: &Mutex<MusicView>,
    shared: &Shared,
    q: &mut QueueState,
) -> Result<After, String> {
    let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut probed = symphonia::default::get_probe()
        .format(
            &hint,
            stream,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|e| e.to_string())?;
    let mut format = probed.format;
    let probed_meta = probed.metadata.get();
    let format_meta = format.metadata();
    let meta = read_meta(
        root,
        path,
        probed_meta.as_ref().and_then(|m| m.current()),
        format_meta.current(),
    );
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("no audio in it")?;
    let total = track.codec_params.n_frames.and_then(|n| {
        let rate = track.codec_params.sample_rate?;
        (rate > 0).then(|| (n / u64::from(rate)) as u32)
    });
    {
        let mut v = view.lock().unwrap_or_else(|e| e.into_inner());
        v.title = meta.title.clone();
        v.artist = meta.artist_display.clone();
        v.total = total;
        v.cover = meta.cover;
    }
    let id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| e.to_string())?;
    let mut resample: Option<Resample> = None;
    let mut out = Vec::new();
    let mut frames_out: u64 = 0;
    let mut secs: u32 = 0;
    let threshold = scrobble_threshold(total);
    let mut scrobbled = false;
    let mut record_scrobble = |played: u32| {
        if scrobbled {
            return;
        }
        scrobbled = true;
        music_store::append_scrobble(
            root,
            &Scrobble {
                ts: music_store::now_unix(),
                path: music_store::rel_key(root, path),
                title: meta.title.clone(),
                artist: meta.artist_name.clone(),
                album: meta.album_name.clone(),
                secs: total.unwrap_or(played).max(played),
            },
        );
        shared.scrobble_gen.fetch_add(1, Ordering::Relaxed);
    };
    loop {
        match rx.try_recv() {
            Ok(cmd) => {
                if let Some(cmd) = handle_live_cmd(cmd, view, q) {
                    return Ok(After::Told(cmd));
                }
            }
            Err(TryRecvError::Disconnected) => return Ok(After::Gone),
            Err(TryRecvError::Empty) => {}
        }
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                if secs >= 1 {
                    record_scrobble(secs);
                }
                return Ok(After::Next);
            }
            Err(Error::ResetRequired) => {
                if secs >= 1 {
                    record_scrobble(secs);
                }
                return Ok(After::Next);
            }
            Err(e) => return Err(e.to_string()),
        };
        if packet.track_id() != id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            Err(Error::DecodeError(_)) => continue,
            Err(e) => return Err(e.to_string()),
        };
        let spec = *decoded.spec();
        let channels = spec.channels.count().max(1);
        let mut samples = SampleBuffer::<f32>::new(decoded.capacity() as u64, spec);
        samples.copy_interleaved_ref(decoded);
        let frames: Vec<[f32; 2]> = samples
            .samples()
            .chunks_exact(channels)
            .map(|f| [f[0], f[channels.min(2) - 1]])
            .collect();
        let rate = shared.rate.load(Ordering::Relaxed).max(1);
        let r = resample.get_or_insert_with(|| Resample::new(spec.rate, rate));
        out.clear();
        r.run(&frames, &mut out);
        frames_out += (out.len() / 2) as u64;
        secs = (frames_out / u64::from(rate)) as u32;
        if secs >= threshold {
            record_scrobble(secs);
        }
        view.lock().unwrap_or_else(|e| e.into_inner()).secs = secs;
        // Waits for room, looking out for a word from the page as it does.
        let mut buf = shared.buf.lock().unwrap_or_else(|e| e.into_inner());
        while buf.len() / 2 > AHEAD_FRAMES {
            buf = shared
                .room
                .wait_timeout(buf, Duration::from_millis(50))
                .map(|(b, _)| b)
                .unwrap_or_else(|e| e.into_inner().0);
            drop(buf);
            match rx.recv_timeout(Duration::ZERO) {
                Ok(cmd) => {
                    if let Some(cmd) = handle_live_cmd(cmd, view, q) {
                        return Ok(After::Told(cmd));
                    }
                }
                Err(RecvTimeoutError::Disconnected) => return Ok(After::Gone),
                Err(RecvTimeoutError::Timeout) => {}
            }
            buf = shared.buf.lock().unwrap_or_else(|e| e.into_inner());
        }
        buf.extend(out.iter().copied());
    }
}

/// Linear resampling from a track's rate to the output's, carried across packets.
struct Resample {
    step: f64,
    pos: f64,
    last: [f32; 2],
}

impl Resample {
    fn new(from: u32, to: u32) -> Resample {
        Resample {
            step: f64::from(from.max(1)) / f64::from(to.max(1)),
            pos: 1.0,
            last: [0.0; 2],
        }
    }

    fn run(&mut self, input: &[[f32; 2]], out: &mut Vec<i16>) {
        let n = input.len();
        if n == 0 {
            return;
        }
        // Frame 0 is the last of the packet before, then this packet's.
        let at = |i: usize| if i == 0 { self.last } else { input[i - 1] };
        while self.pos < n as f64 {
            let i = self.pos as usize;
            let f = (self.pos - i as f64) as f32;
            let (a, b) = (at(i), at(i + 1));
            for c in 0..2 {
                let v = a[c] + (b[c] - a[c]) * f;
                out.push((v.clamp(-1.0, 1.0) * 32767.0) as i16);
            }
            self.pos += self.step;
        }
        self.pos -= n as f64;
        self.last = input[n - 1];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_rate_passes_every_frame_through_a_frame_behind() {
        let mut r = Resample::new(48_000, 48_000);
        let mut out = Vec::new();
        r.run(&[[0.5, -0.5]; 100], &mut out);
        r.run(&[[0.25, 0.25]; 100], &mut out);
        assert_eq!(out.len(), 2 * 199);
        assert_eq!(out[0], (0.5 * 32767.0) as i16);
        assert_eq!(out[1], (-0.5 * 32767.0) as i16);
        assert_eq!(
            out[2 * 99],
            (0.5 * 32767.0) as i16,
            "the last frame was not carried over"
        );
    }

    #[test]
    fn half_the_rate_makes_twice_the_frames() {
        let mut r = Resample::new(24_000, 48_000);
        let mut out = Vec::new();
        for _ in 0..10 {
            r.run(&[[0.25, 0.25]; 100], &mut out);
        }
        assert!((out.len() as i64 / 2 - 2000).abs() <= 2, "{}", out.len());
    }

    #[test]
    fn shuffle_keeps_current_track_and_restores_original_order() {
        let mut q = QueueState::new();
        let tracks: Vec<PathBuf> = (0..10)
            .map(|i| PathBuf::from(format!("t{i}.mp3")))
            .collect();
        q.load(tracks.clone(), 4);
        assert_eq!(q.queue[q.at], PathBuf::from("t4.mp3"));

        q.set_shuffle(true);
        assert_eq!(q.at, 0);
        assert_eq!(q.queue[0], PathBuf::from("t4.mp3"));
        assert_eq!(q.queue.len(), 10);

        q.set_shuffle(false);
        assert_eq!(q.queue, tracks);
        assert_eq!(q.at, 4);
    }

    #[test]
    fn repeat_modes_and_queue_insertions_behave_correctly() {
        let mut q = QueueState::new();
        q.load(vec![PathBuf::from("a.mp3"), PathBuf::from("b.mp3")], 0);
        q.play_next(vec![PathBuf::from("next.mp3")]);
        q.enqueue(vec![PathBuf::from("last.mp3")]);
        assert_eq!(
            q.queue,
            vec![
                PathBuf::from("a.mp3"),
                PathBuf::from("next.mp3"),
                PathBuf::from("b.mp3"),
                PathBuf::from("last.mp3"),
            ]
        );

        q.repeat = RepeatMode::One;
        assert!(q.advance());
        assert_eq!(q.at, 0);

        q.repeat = RepeatMode::All;
        q.at = 3;
        assert!(q.advance());
        assert_eq!(q.at, 0);
        assert!(q.skip(-1));
        assert_eq!(q.at, 3);

        q.repeat = RepeatMode::Off;
        assert!(!q.advance());
    }
}
