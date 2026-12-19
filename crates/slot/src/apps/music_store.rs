//! Persistent state for the music player: a cached tag index for large collections, liked songs,
//! playlists (including `.m3u` / `.m3u8` files in `Music/`), and a Last.fm-style scrobble log and
//! listening-stats aggregator.
//!
//! All user data lives under `Config/music/` on the card:
//! - `index.json`      — cached audio tags keyed by relative path, invalidated by `(size, mtime)`
//! - `likes.json`      — liked track relative paths (ordered by most recently liked)
//! - `playlists.json`  — user playlists `{ name, tracks }`
//! - `scrobbles.jsonl` — append-only listening history, one JSON object per scrobble

use std::collections::{HashMap, HashSet};
use std::fs::OpenOptions;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use symphonia::core::codecs::CODEC_TYPE_NULL;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardTagKey};
use symphonia::core::probe::Hint;

use super::music;

const STORE_DIR: &str = "Config/music";
const INDEX_FILE: &str = "Config/music/index.json";
const LIKES_FILE: &str = "Config/music/likes.json";
const PLAYLISTS_FILE: &str = "Config/music/playlists.json";
const SCROBBLES_FILE: &str = "Config/music/scrobbles.jsonl";

/// One track in the library, with cached metadata when probed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackEntry {
    pub path: PathBuf,
    /// Relative path under `Music/` using forward slashes, used as a stable key.
    pub rel: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub track_num: Option<u32>,
    pub duration: Option<u32>,
    pub size: u64,
    pub mtime: u64,
    pub tagged: bool,
}

impl TrackEntry {
    pub fn display_artist_album(&self) -> String {
        match (self.artist.is_empty(), self.album.is_empty()) {
            (false, false) => format!("{} · {}", self.artist, self.album),
            (false, true) => self.artist.clone(),
            (true, false) => self.album.clone(),
            (true, true) => String::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Playlist {
    pub name: String,
    /// Relative paths under `Music/`.
    pub tracks: Vec<String>,
    /// Imported `.m3u` / `.m3u8` playlists are read-only in the UI.
    pub readonly: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Scrobble {
    pub ts: u64,
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub secs: u32,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum StatsWindow {
    #[default]
    AllTime,
    Month,
    Week,
}

impl StatsWindow {
    pub fn label(self) -> &'static str {
        match self {
            StatsWindow::AllTime => "All time",
            StatsWindow::Month => "30 days",
            StatsWindow::Week => "7 days",
        }
    }

    pub fn next(self) -> Self {
        match self {
            StatsWindow::AllTime => StatsWindow::Month,
            StatsWindow::Month => StatsWindow::Week,
            StatsWindow::Week => StatsWindow::AllTime,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            StatsWindow::AllTime => StatsWindow::Week,
            StatsWindow::Month => StatsWindow::AllTime,
            StatsWindow::Week => StatsWindow::Month,
        }
    }

    fn cutoff(self, now: u64) -> u64 {
        match self {
            StatsWindow::AllTime => 0,
            StatsWindow::Month => now.saturating_sub(30 * 86_400),
            StatsWindow::Week => now.saturating_sub(7 * 86_400),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArtistSummary {
    pub name: String,
    pub songs: usize,
    pub albums: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlbumSummary {
    pub name: String,
    pub artist: String,
    pub songs: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StatsRow {
    pub name: String,
    pub detail: String,
    pub value: String,
    pub fraction: f32,
    pub path: Option<PathBuf>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct MusicStats {
    pub total_plays: u32,
    pub total_secs: u64,
    pub unique_tracks: usize,
    pub unique_artists: usize,
    pub top_artists: Vec<StatsRow>,
    pub top_albums: Vec<StatsRow>,
    pub top_tracks: Vec<StatsRow>,
    pub recent: Vec<StatsRow>,
}

/// Stable relative key for a track under `root/Music/`.
pub fn rel_key(root: &Path, path: &Path) -> String {
    let base = root.join(music::DIR);
    let rel = path.strip_prefix(&base).unwrap_or(path);
    rel.to_string_lossy().replace('\\', "/")
}

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Appends one scrobble to `Config/music/scrobbles.jsonl`. Safe to call from the playback thread.
pub fn append_scrobble(root: &Path, scrobble: &Scrobble) {
    let dir = root.join(STORE_DIR);
    if std::fs::create_dir_all(&dir).is_err() {
        return;
    }
    let line = json!({
        "ts": scrobble.ts,
        "path": scrobble.path,
        "title": scrobble.title,
        "artist": scrobble.artist,
        "album": scrobble.album,
        "secs": scrobble.secs,
    })
    .to_string();
    if let Ok(mut f) = OpenOptions::new()
        .create(true)
        .append(true)
        .open(root.join(SCROBBLES_FILE))
    {
        let _ = writeln!(f, "{line}");
    }
}

pub fn format_duration(secs: u64) -> String {
    let mins = secs / 60;
    let hours = mins / 60;
    let rem = mins % 60;
    if hours > 0 {
        format!("{hours}h {rem:02}m")
    } else if mins > 0 {
        format!("{mins}m")
    } else if secs > 0 {
        format!("{secs}s")
    } else {
        "0m".into()
    }
}

pub fn relative_time(ts: u64, now: u64) -> String {
    if ts == 0 || now < ts {
        return "Just now".into();
    }
    let diff = now - ts;
    if diff < 60 {
        "Just now".into()
    } else if diff < 3_600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86_400 {
        format!("{}h ago", diff / 3_600)
    } else if diff < 7 * 86_400 {
        format!("{}d ago", diff / 86_400)
    } else {
        format!("{}w ago", diff / (7 * 86_400))
    }
}

struct IndexedTag {
    rel: String,
    title: String,
    artist: String,
    album: String,
    track_num: Option<u32>,
    duration: Option<u32>,
}

/// Manages the music library, cached tag index, likes, playlists, and scrobble history.
pub struct MusicStore {
    root: PathBuf,
    pub tracks: Vec<TrackEntry>,
    by_rel: HashMap<String, usize>,
    likes: Vec<String>,
    like_set: HashSet<String>,
    playlists: Vec<Playlist>,
    m3u_playlists: Vec<Playlist>,
    scrobbles: Vec<Scrobble>,
    pub indexing: bool,
    index_rx: Option<Receiver<IndexedTag>>,
    index_stop: Arc<AtomicBool>,
}

impl Drop for MusicStore {
    fn drop(&mut self) {
        self.index_stop.store(true, Ordering::Relaxed);
    }
}

impl MusicStore {
    pub fn open(root: &Path) -> MusicStore {
        let root = root.to_path_buf();
        let cached = read_index(&root);
        let likes = read_likes(&root);
        let like_set: HashSet<String> = likes.iter().cloned().collect();
        let playlists = read_playlists(&root);
        let scrobbles = read_scrobbles(&root);
        let m3u_playlists = scan_m3u_playlists(&root);

        let files = music::tracks(&root.join(music::DIR));
        let mut tracks = Vec::with_capacity(files.len());
        let mut by_rel = HashMap::with_capacity(files.len());
        let mut to_probe: Vec<(String, PathBuf, u64, u64)> = Vec::new();

        for path in files {
            let rel = rel_key(&root, &path);
            let (size, mtime) = file_sig(&path);
            let entry = match cached.get(&rel) {
                Some(c) if c.size == size && c.mtime == mtime => TrackEntry {
                    path,
                    rel: rel.clone(),
                    title: c.title.clone(),
                    artist: c.artist.clone(),
                    album: c.album.clone(),
                    track_num: c.track_num,
                    duration: c.duration,
                    size,
                    mtime,
                    tagged: true,
                },
                _ => {
                    let fallback_title = music::name(&path);
                    let fallback_album = music::album(&root, &path);
                    to_probe.push((rel.clone(), path.clone(), size, mtime));
                    TrackEntry {
                        path,
                        rel: rel.clone(),
                        title: fallback_title,
                        artist: String::new(),
                        album: fallback_album,
                        track_num: None,
                        duration: None,
                        size,
                        mtime,
                        tagged: false,
                    }
                }
            };
            by_rel.insert(rel, tracks.len());
            tracks.push(entry);
        }

        let index_stop = Arc::new(AtomicBool::new(false));
        let (indexing, index_rx) = if to_probe.is_empty() {
            (false, None)
        } else {
            let (tx, rx) = channel();
            let stop = index_stop.clone();
            let root_bg = root.clone();
            let _ = std::thread::Builder::new()
                .name("slot-music-index".into())
                .spawn(move || {
                    for (rel, path, _, _) in to_probe {
                        if stop.load(Ordering::Relaxed) {
                            return;
                        }
                        if let Some(tag) = probe_tags(&root_bg, &rel, &path) {
                            if tx.send(tag).is_err() {
                                return;
                            }
                        }
                    }
                });
            (true, Some(rx))
        };

        MusicStore {
            root,
            tracks,
            by_rel,
            likes,
            like_set,
            playlists,
            m3u_playlists,
            scrobbles,
            indexing,
            index_rx,
            index_stop,
        }
    }

    /// Drains any newly probed tags from the background indexer; writes `index.json` when done.
    pub fn poll_index(&mut self) -> bool {
        let Some(rx) = &self.index_rx else {
            return false;
        };
        let mut changed = false;
        let mut finished = false;
        for _ in 0..64 {
            match rx.try_recv() {
                Ok(tag) => {
                    if let Some(&idx) = self.by_rel.get(&tag.rel) {
                        let t = &mut self.tracks[idx];
                        t.title = tag.title;
                        t.artist = tag.artist;
                        t.album = tag.album;
                        t.track_num = tag.track_num;
                        t.duration = tag.duration;
                        t.tagged = true;
                        changed = true;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    finished = true;
                    break;
                }
            }
        }
        if finished {
            self.index_rx = None;
            self.indexing = false;
            write_index(&self.root, &self.tracks);
            changed = true;
        }
        changed
    }

    pub fn reload_scrobbles(&mut self) {
        self.scrobbles = read_scrobbles(&self.root);
    }

    pub fn track_for_path(&self, path: &Path) -> Option<&TrackEntry> {
        let rel = rel_key(&self.root, path);
        self.by_rel.get(&rel).map(|&i| &self.tracks[i])
    }

    pub fn is_liked(&self, path: &Path) -> bool {
        self.like_set.contains(&rel_key(&self.root, path))
    }

    /// Toggles liked status for `path`. Returns the new liked state.
    pub fn toggle_like(&mut self, path: &Path) -> bool {
        let rel = rel_key(&self.root, path);
        let now_liked = if self.like_set.remove(&rel) {
            self.likes.retain(|r| r != &rel);
            false
        } else {
            self.like_set.insert(rel.clone());
            self.likes.insert(0, rel);
            true
        };
        write_likes(&self.root, &self.likes);
        now_liked
    }

    pub fn liked_tracks(&self) -> Vec<&TrackEntry> {
        self.likes
            .iter()
            .filter_map(|rel| self.by_rel.get(rel).map(|&i| &self.tracks[i]))
            .collect()
    }

    pub fn all_playlists(&self) -> Vec<&Playlist> {
        self.playlists
            .iter()
            .chain(self.m3u_playlists.iter())
            .collect()
    }

    pub fn user_playlists(&self) -> &[Playlist] {
        &self.playlists
    }

    pub fn find_playlist(&self, name: &str) -> Option<&Playlist> {
        self.playlists
            .iter()
            .chain(self.m3u_playlists.iter())
            .find(|p| p.name == name)
    }

    pub fn create_playlist(&mut self, name: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Playlist name cannot be empty".into());
        }
        if self.find_playlist(name).is_some() {
            return Err(format!("Playlist \"{name}\" already exists"));
        }
        self.playlists.push(Playlist {
            name: name.to_string(),
            tracks: Vec::new(),
            readonly: false,
        });
        write_playlists(&self.root, &self.playlists);
        Ok(name.to_string())
    }

    pub fn rename_playlist(&mut self, old: &str, new: &str) -> Result<String, String> {
        let new = new.trim();
        if new.is_empty() {
            return Err("Playlist name cannot be empty".into());
        }
        if old == new {
            return Ok(new.to_string());
        }
        if self.find_playlist(new).is_some() {
            return Err(format!("Playlist \"{new}\" already exists"));
        }
        let Some(pl) = self.playlists.iter_mut().find(|p| p.name == old) else {
            return Err("Playlist cannot be renamed".into());
        };
        pl.name = new.to_string();
        write_playlists(&self.root, &self.playlists);
        Ok(new.to_string())
    }

    pub fn delete_playlist(&mut self, name: &str) -> Result<(), String> {
        let before = self.playlists.len();
        self.playlists.retain(|p| p.name != name);
        if self.playlists.len() == before {
            return Err("Playlist cannot be deleted".into());
        }
        write_playlists(&self.root, &self.playlists);
        Ok(())
    }

    /// Adds `path` to `playlist`. Returns `Ok(true)` if added, `Ok(false)` if already present.
    pub fn add_to_playlist(&mut self, playlist: &str, path: &Path) -> Result<bool, String> {
        let rel = rel_key(&self.root, path);
        let Some(pl) = self.playlists.iter_mut().find(|p| p.name == playlist) else {
            return Err("Playlist not found".into());
        };
        if pl.tracks.iter().any(|t| t == &rel) {
            return Ok(false);
        }
        pl.tracks.push(rel);
        write_playlists(&self.root, &self.playlists);
        Ok(true)
    }

    pub fn remove_from_playlist(&mut self, playlist: &str, index: usize) -> Result<(), String> {
        let Some(pl) = self.playlists.iter_mut().find(|p| p.name == playlist) else {
            return Err("Playlist not found".into());
        };
        if index >= pl.tracks.len() {
            return Err("Song not in playlist".into());
        }
        pl.tracks.remove(index);
        write_playlists(&self.root, &self.playlists);
        Ok(())
    }

    pub fn playlist_tracks(&self, name: &str) -> Vec<&TrackEntry> {
        let Some(pl) = self.find_playlist(name) else {
            return Vec::new();
        };
        pl.tracks
            .iter()
            .filter_map(|rel| self.by_rel.get(rel).map(|&i| &self.tracks[i]))
            .collect()
    }

    pub fn artists(&self) -> Vec<ArtistSummary> {
        let mut map: HashMap<String, (usize, HashSet<String>)> = HashMap::new();
        for t in &self.tracks {
            let key = if t.artist.is_empty() {
                "Unknown Artist".to_string()
            } else {
                t.artist.clone()
            };
            let entry = map.entry(key).or_insert_with(|| (0, HashSet::new()));
            entry.0 += 1;
            if !t.album.is_empty() {
                entry.1.insert(t.album.clone());
            }
        }
        let mut out: Vec<ArtistSummary> = map
            .into_iter()
            .map(|(name, (songs, albums))| ArtistSummary {
                name,
                songs,
                albums: albums.len(),
            })
            .collect();
        out.sort_by(|a, b| {
            let a_unk = a.name == "Unknown Artist";
            let b_unk = b.name == "Unknown Artist";
            a_unk
                .cmp(&b_unk)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        out
    }

    pub fn albums(&self) -> Vec<AlbumSummary> {
        let mut map: HashMap<String, (String, usize)> = HashMap::new();
        for t in &self.tracks {
            let key = if t.album.is_empty() {
                "Loose Songs".to_string()
            } else {
                t.album.clone()
            };
            let entry = map.entry(key).or_insert_with(|| (t.artist.clone(), 0));
            if entry.0.is_empty() && !t.artist.is_empty() {
                entry.0 = t.artist.clone();
            }
            entry.1 += 1;
        }
        let mut out: Vec<AlbumSummary> = map
            .into_iter()
            .map(|(name, (artist, songs))| AlbumSummary {
                name,
                artist,
                songs,
            })
            .collect();
        out.sort_by(|a, b| {
            let a_loose = a.name == "Loose Songs";
            let b_loose = b.name == "Loose Songs";
            a_loose
                .cmp(&b_loose)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        out
    }

    pub fn tracks_for_artist(&self, artist: &str) -> Vec<&TrackEntry> {
        let want_unknown = artist == "Unknown Artist";
        let mut out: Vec<&TrackEntry> = self
            .tracks
            .iter()
            .filter(|t| {
                if want_unknown {
                    t.artist.is_empty()
                } else {
                    t.artist == artist
                }
            })
            .collect();
        out.sort_by(|a, b| {
            a.album
                .to_lowercase()
                .cmp(&b.album.to_lowercase())
                .then_with(|| {
                    a.track_num
                        .unwrap_or(u32::MAX)
                        .cmp(&b.track_num.unwrap_or(u32::MAX))
                })
                .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
        });
        out
    }

    pub fn tracks_for_album(&self, album: &str) -> Vec<&TrackEntry> {
        let want_loose = album == "Loose Songs";
        let mut out: Vec<&TrackEntry> = self
            .tracks
            .iter()
            .filter(|t| {
                if want_loose {
                    t.album.is_empty()
                } else {
                    t.album == album
                }
            })
            .collect();
        out.sort_by(|a, b| {
            a.track_num
                .unwrap_or(u32::MAX)
                .cmp(&b.track_num.unwrap_or(u32::MAX))
                .then_with(|| a.rel.to_lowercase().cmp(&b.rel.to_lowercase()))
        });
        out
    }

    pub fn search(&self, query: &str) -> Vec<&TrackEntry> {
        let q = query.trim().to_lowercase();
        if q.is_empty() {
            return self.tracks.iter().collect();
        }
        self.tracks
            .iter()
            .filter(|t| {
                t.title.to_lowercase().contains(&q)
                    || t.artist.to_lowercase().contains(&q)
                    || t.album.to_lowercase().contains(&q)
                    || t.rel.to_lowercase().contains(&q)
            })
            .collect()
    }

    /// Aggregates Last.fm-style listening stats over `window`.
    pub fn stats(&self, window: StatsWindow, now: u64) -> MusicStats {
        let cutoff = window.cutoff(now);
        let filtered: Vec<&Scrobble> = self.scrobbles.iter().filter(|s| s.ts >= cutoff).collect();
        if filtered.is_empty() {
            return MusicStats::default();
        }

        let mut total_secs: u64 = 0;
        let mut artists: HashMap<String, (u32, u64)> = HashMap::new();
        let mut albums: HashMap<String, (String, u32)> = HashMap::new();
        let mut tracks: HashMap<String, (String, String, u32)> = HashMap::new();

        for s in &filtered {
            total_secs += u64::from(s.secs);
            let artist_key = if s.artist.is_empty() {
                "Unknown Artist".to_string()
            } else {
                s.artist.clone()
            };
            let a = artists.entry(artist_key.clone()).or_insert((0, 0));
            a.0 += 1;
            a.1 += u64::from(s.secs);

            if !s.album.is_empty() {
                let alb = albums
                    .entry(s.album.clone())
                    .or_insert_with(|| (s.artist.clone(), 0));
                if alb.0.is_empty() && !s.artist.is_empty() {
                    alb.0 = s.artist.clone();
                }
                alb.1 += 1;
            }

            let tr = tracks
                .entry(s.path.clone())
                .or_insert_with(|| (s.title.clone(), s.artist.clone(), 0));
            if !s.title.is_empty() {
                tr.0 = s.title.clone();
            }
            if !s.artist.is_empty() {
                tr.1 = s.artist.clone();
            }
            tr.2 += 1;
        }

        let unique_artists = artists.len();
        let unique_tracks = tracks.len();

        let mut top_artists_vec: Vec<(String, u32, u64)> = artists
            .into_iter()
            .map(|(k, (plays, secs))| (k, plays, secs))
            .collect();
        top_artists_vec.sort_by(|a, b| {
            b.1.cmp(&a.1)
                .then_with(|| b.2.cmp(&a.2))
                .then_with(|| a.0.cmp(&b.0))
        });
        let max_artist = top_artists_vec.first().map(|x| x.1).unwrap_or(1).max(1);
        let top_artists = top_artists_vec
            .into_iter()
            .take(15)
            .map(|(name, plays, secs)| StatsRow {
                name,
                detail: format_duration(secs),
                value: format!("{plays} {}", if plays == 1 { "play" } else { "plays" }),
                fraction: plays as f32 / max_artist as f32,
                path: None,
            })
            .collect();

        let mut top_albums_vec: Vec<(String, String, u32)> = albums
            .into_iter()
            .map(|(k, (artist, plays))| (k, artist, plays))
            .collect();
        top_albums_vec.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));
        let max_album = top_albums_vec.first().map(|x| x.2).unwrap_or(1).max(1);
        let top_albums = top_albums_vec
            .into_iter()
            .take(15)
            .map(|(name, artist, plays)| StatsRow {
                name,
                detail: artist,
                value: format!("{plays} {}", if plays == 1 { "play" } else { "plays" }),
                fraction: plays as f32 / max_album as f32,
                path: None,
            })
            .collect();

        let mut top_tracks_vec: Vec<(String, String, String, u32)> = tracks
            .into_iter()
            .map(|(path, (title, artist, plays))| (path, title, artist, plays))
            .collect();
        top_tracks_vec.sort_by(|a, b| b.3.cmp(&a.3).then_with(|| a.1.cmp(&b.1)));
        let max_track = top_tracks_vec.first().map(|x| x.3).unwrap_or(1).max(1);
        let top_tracks = top_tracks_vec
            .into_iter()
            .take(20)
            .map(|(rel, title, artist, plays)| {
                let path = self.by_rel.get(&rel).map(|&i| self.tracks[i].path.clone());
                StatsRow {
                    name: if title.is_empty() { rel } else { title },
                    detail: artist,
                    value: format!("{plays} {}", if plays == 1 { "play" } else { "plays" }),
                    fraction: plays as f32 / max_track as f32,
                    path,
                }
            })
            .collect();

        let recent = filtered
            .iter()
            .rev()
            .take(30)
            .map(|s| {
                let path = self
                    .by_rel
                    .get(&s.path)
                    .map(|&i| self.tracks[i].path.clone());
                StatsRow {
                    name: if s.title.is_empty() {
                        s.path.clone()
                    } else {
                        s.title.clone()
                    },
                    detail: s.artist.clone(),
                    value: relative_time(s.ts, now),
                    fraction: 0.0,
                    path,
                }
            })
            .collect();

        MusicStats {
            total_plays: filtered.len() as u32,
            total_secs,
            unique_tracks,
            unique_artists,
            top_artists,
            top_albums,
            top_tracks,
            recent,
        }
    }
}

fn file_sig(path: &Path) -> (u64, u64) {
    let Ok(meta) = std::fs::metadata(path) else {
        return (0, 0);
    };
    let size = meta.len();
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (size, mtime)
}

fn probe_tags(root: &Path, rel: &str, path: &Path) -> Option<IndexedTag> {
    let file = std::fs::File::open(path).ok()?;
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
        .ok()?;
    let mut format = probed.format;
    let duration = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .and_then(|t| {
            let n = t.codec_params.n_frames?;
            let rate = t.codec_params.sample_rate?;
            (rate > 0).then(|| (n / u64::from(rate)) as u32)
        });
    let probed_meta = probed.metadata.get();
    let format_meta = format.metadata();
    let (title, artist, album, track_num) = extract_tags(
        root,
        path,
        probed_meta.as_ref().and_then(|m| m.current()),
        format_meta.current(),
    );
    Some(IndexedTag {
        rel: rel.to_string(),
        title,
        artist,
        album,
        track_num,
        duration,
    })
}

fn extract_tags(
    root: &Path,
    path: &Path,
    probed: Option<&MetadataRevision>,
    format: Option<&MetadataRevision>,
) -> (String, String, String, Option<u32>) {
    let mut title = None;
    let mut artist = None;
    let mut album_artist = None;
    let mut album = None;
    let mut track_num = None;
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
                Some(StandardTagKey::Album) if album.is_none() => album = Some(val.to_string()),
                Some(StandardTagKey::TrackNumber) if track_num.is_none() => {
                    track_num = val
                        .split('/')
                        .next()
                        .and_then(|n| n.trim().parse::<u32>().ok());
                }
                _ => {}
            }
        }
    }
    let title = title.unwrap_or_else(|| music::name(path));
    let artist = artist.or(album_artist).unwrap_or_default();
    let album = album.unwrap_or_else(|| music::album(root, path));
    (title, artist, album, track_num)
}

struct CachedMeta {
    size: u64,
    mtime: u64,
    title: String,
    artist: String,
    album: String,
    track_num: Option<u32>,
    duration: Option<u32>,
}

fn read_index(root: &Path) -> HashMap<String, CachedMeta> {
    let Ok(text) = std::fs::read_to_string(root.join(INDEX_FILE)) else {
        return HashMap::new();
    };
    let Ok(Value::Object(map)) = serde_json::from_str::<Value>(&text) else {
        return HashMap::new();
    };
    let mut out = HashMap::with_capacity(map.len());
    for (k, v) in map {
        let Some(obj) = v.as_object() else { continue };
        let size = obj.get("size").and_then(Value::as_u64).unwrap_or(0);
        let mtime = obj.get("mtime").and_then(Value::as_u64).unwrap_or(0);
        let title = obj
            .get("title")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let artist = obj
            .get("artist")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let album = obj
            .get("album")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let track_num = obj.get("track").and_then(Value::as_u64).map(|n| n as u32);
        let duration = obj.get("dur").and_then(Value::as_u64).map(|n| n as u32);
        out.insert(
            k,
            CachedMeta {
                size,
                mtime,
                title,
                artist,
                album,
                track_num,
                duration,
            },
        );
    }
    out
}

fn write_index(root: &Path, tracks: &[TrackEntry]) {
    let _ = std::fs::create_dir_all(root.join(STORE_DIR));
    let mut map = serde_json::Map::with_capacity(tracks.len());
    for t in tracks.iter().filter(|t| t.tagged) {
        let mut obj = serde_json::Map::new();
        obj.insert("size".into(), json!(t.size));
        obj.insert("mtime".into(), json!(t.mtime));
        obj.insert("title".into(), json!(t.title));
        obj.insert("artist".into(), json!(t.artist));
        obj.insert("album".into(), json!(t.album));
        if let Some(n) = t.track_num {
            obj.insert("track".into(), json!(n));
        }
        if let Some(d) = t.duration {
            obj.insert("dur".into(), json!(d));
        }
        map.insert(t.rel.clone(), Value::Object(obj));
    }
    if let Ok(bytes) = serde_json::to_vec(&Value::Object(map)) {
        let _ = slot_store::atomic_write(&root.join(INDEX_FILE), &bytes);
    }
}

fn read_likes(root: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(root.join(LIKES_FILE)) else {
        return Vec::new();
    };
    let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    arr.into_iter()
        .filter_map(|v| v.as_str().map(str::to_string))
        .collect()
}

fn write_likes(root: &Path, likes: &[String]) {
    let _ = std::fs::create_dir_all(root.join(STORE_DIR));
    let val = Value::Array(likes.iter().cloned().map(Value::String).collect());
    if let Ok(bytes) = serde_json::to_vec_pretty(&val) {
        let _ = slot_store::atomic_write(&root.join(LIKES_FILE), &bytes);
    }
}

fn read_playlists(root: &Path) -> Vec<Playlist> {
    let Ok(text) = std::fs::read_to_string(root.join(PLAYLISTS_FILE)) else {
        return Vec::new();
    };
    let Ok(Value::Array(arr)) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    arr.into_iter()
        .filter_map(|v| {
            let name = v.get("name")?.as_str()?.to_string();
            let tracks = v
                .get("tracks")
                .and_then(Value::as_array)
                .map(|a| {
                    a.iter()
                        .filter_map(|t| t.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            Some(Playlist {
                name,
                tracks,
                readonly: false,
            })
        })
        .collect()
}

fn write_playlists(root: &Path, playlists: &[Playlist]) {
    let _ = std::fs::create_dir_all(root.join(STORE_DIR));
    let arr: Vec<Value> = playlists
        .iter()
        .filter(|p| !p.readonly)
        .map(|p| json!({ "name": p.name, "tracks": p.tracks }))
        .collect();
    if let Ok(bytes) = serde_json::to_vec_pretty(&Value::Array(arr)) {
        let _ = slot_store::atomic_write(&root.join(PLAYLISTS_FILE), &bytes);
    }
}

fn read_scrobbles(root: &Path) -> Vec<Scrobble> {
    let Ok(file) = std::fs::File::open(root.join(SCROBBLES_FILE)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            continue;
        };
        let Some(path) = v.get("path").and_then(Value::as_str) else {
            continue;
        };
        out.push(Scrobble {
            ts: v.get("ts").and_then(Value::as_u64).unwrap_or(0),
            path: path.to_string(),
            title: v
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            artist: v
                .get("artist")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            album: v
                .get("album")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_string(),
            secs: v.get("secs").and_then(Value::as_u64).unwrap_or(0) as u32,
        });
    }
    out
}

/// Scans `Music/` for `.m3u` / `.m3u8` files and turns them into playable playlists.
fn scan_m3u_playlists(root: &Path) -> Vec<Playlist> {
    let base = root.join(music::DIR);
    let mut out = Vec::new();
    let mut dirs = vec![base.clone()];
    while let Some(dir) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let is_m3u = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("m3u") || e.eq_ignore_ascii_case("m3u8"));
            if !is_m3u {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let parent = path.parent().unwrap_or(&base);
            let mut tracks = Vec::new();
            for line in text.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with('#') {
                    continue;
                }
                let candidate = parent.join(line.replace('\\', "/"));
                if candidate.is_file() {
                    tracks.push(rel_key(root, &candidate));
                }
            }
            if !tracks.is_empty() {
                out.push(Playlist {
                    name: music::name(&path),
                    tracks,
                    readonly: true,
                });
            }
        }
    }
    out.sort_by_key(|p| p.name.to_lowercase());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        if let Some(p) = path.parent() {
            std::fs::create_dir_all(p).unwrap();
        }
        std::fs::write(path, b"not-audio").unwrap();
    }

    #[test]
    fn likes_and_playlists_persist_across_reopens() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("Music/Album A/01 Song.mp3");
        let b = d.path().join("Music/Album B/02 Track.mp3");
        touch(&a);
        touch(&b);

        let mut store = MusicStore::open(d.path());
        assert!(!store.is_liked(&a));
        assert!(store.toggle_like(&a));
        assert!(store.is_liked(&a));
        assert_eq!(store.liked_tracks().len(), 1);

        store.create_playlist("Road Trip").unwrap();
        assert!(store.add_to_playlist("Road Trip", &a).unwrap());
        assert!(!store.add_to_playlist("Road Trip", &a).unwrap());
        assert!(store.add_to_playlist("Road Trip", &b).unwrap());
        store.rename_playlist("Road Trip", "Night Drive").unwrap();

        let mut reopened = MusicStore::open(d.path());
        assert!(reopened.is_liked(&a));
        assert!(!reopened.is_liked(&b));
        assert_eq!(reopened.playlist_tracks("Night Drive").len(), 2);
        reopened.remove_from_playlist("Night Drive", 0).unwrap();
        assert_eq!(reopened.playlist_tracks("Night Drive").len(), 1);
        reopened.delete_playlist("Night Drive").unwrap();
        assert!(reopened.find_playlist("Night Drive").is_none());
    }

    #[test]
    fn scrobbles_aggregate_lastfm_stats_by_time_window() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("Music/Artist1/Song1.mp3");
        let b = d.path().join("Music/Artist2/Song2.mp3");
        touch(&a);
        touch(&b);

        let now = 1_750_000_000u64;
        // 40 days ago (AllTime only)
        append_scrobble(
            d.path(),
            &Scrobble {
                ts: now - 40 * 86_400,
                path: rel_key(d.path(), &b),
                title: "Song2".into(),
                artist: "Artist2".into(),
                album: "Alb2".into(),
                secs: 200,
            },
        );
        // 10 days ago (AllTime + Month)
        append_scrobble(
            d.path(),
            &Scrobble {
                ts: now - 10 * 86_400,
                path: rel_key(d.path(), &a),
                title: "Song1".into(),
                artist: "Artist1".into(),
                album: "Alb1".into(),
                secs: 180,
            },
        );
        // 1 hour ago (AllTime + Month + Week)
        append_scrobble(
            d.path(),
            &Scrobble {
                ts: now - 3_600,
                path: rel_key(d.path(), &a),
                title: "Song1".into(),
                artist: "Artist1".into(),
                album: "Alb1".into(),
                secs: 180,
            },
        );

        let store = MusicStore::open(d.path());
        let all = store.stats(StatsWindow::AllTime, now);
        assert_eq!(all.total_plays, 3);
        assert_eq!(all.total_secs, 560);
        assert_eq!(all.unique_artists, 2);
        assert_eq!(all.unique_tracks, 2);
        assert_eq!(all.top_artists[0].name, "Artist1");
        assert_eq!(all.top_artists[0].value, "2 plays");
        assert_eq!(all.recent[0].name, "Song1");
        assert_eq!(all.recent[0].value, "1h ago");

        let month = store.stats(StatsWindow::Month, now);
        assert_eq!(month.total_plays, 2);

        let week = store.stats(StatsWindow::Week, now);
        assert_eq!(week.total_plays, 1);
    }

    #[test]
    fn m3u_playlists_are_discovered() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("Music/Alb/01.mp3");
        touch(&a);
        std::fs::write(d.path().join("Music/Mix.m3u"), "#EXTM3U\nAlb/01.mp3\n").unwrap();
        let store = MusicStore::open(d.path());
        assert_eq!(store.playlist_tracks("Mix").len(), 1);
    }
}
