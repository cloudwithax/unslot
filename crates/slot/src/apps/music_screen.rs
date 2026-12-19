//! The Music app's screen controller: tabs for All, Artists, Albums, Liked, Playlists, Queue,
//! and Last.fm-like Stats, plus drill-down navigation, search, fast paging for large libraries,
//! and context menus for shuffle, repeat, liking, queueing, and playlist management.

use std::path::{Path, PathBuf};

use slot_input::Btn;
use slot_ui::{
    ButtonLegend, Legend, Menu, MenuRow, MusicPage, MusicRepeat, MusicRowKind, MusicStatsSummary,
    MusicTrack,
};

use super::music::{self, Music, MusicView, RepeatMode};
use super::music_store::{self, MusicStore, StatsWindow};

const PAGE_JUMP: usize = 10;

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum MusicTab {
    All,
    Artists,
    Albums,
    Liked,
    Playlists,
    Queue,
    Stats,
}

impl MusicTab {
    const ALL: [MusicTab; 7] = [
        MusicTab::All,
        MusicTab::Artists,
        MusicTab::Albums,
        MusicTab::Liked,
        MusicTab::Playlists,
        MusicTab::Queue,
        MusicTab::Stats,
    ];

    fn index(self) -> usize {
        Self::ALL.iter().position(|&t| t == self).unwrap_or(0)
    }

    fn label(self) -> &'static str {
        match self {
            MusicTab::All => "All",
            MusicTab::Artists => "Artists",
            MusicTab::Albums => "Albums",
            MusicTab::Liked => "Liked",
            MusicTab::Playlists => "Playlists",
            MusicTab::Queue => "Queue",
            MusicTab::Stats => "Stats",
        }
    }

    fn next(self) -> Self {
        Self::ALL[(self.index() + 1) % Self::ALL.len()]
    }

    fn prev(self) -> Self {
        Self::ALL[(self.index() + Self::ALL.len() - 1) % Self::ALL.len()]
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum StatsSection {
    TopArtists,
    TopAlbums,
    TopTracks,
    Recent,
}

impl StatsSection {
    const ALL: [StatsSection; 4] = [
        StatsSection::TopArtists,
        StatsSection::TopAlbums,
        StatsSection::TopTracks,
        StatsSection::Recent,
    ];

    fn label(self) -> &'static str {
        match self {
            StatsSection::TopArtists => "Top Artists",
            StatsSection::TopAlbums => "Top Albums",
            StatsSection::TopTracks => "Top Tracks",
            StatsSection::Recent => "Recent Plays",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum MusicDrill {
    Artist(String),
    Album(String),
    Playlist(String),
    Stats(StatsSection),
}

/// What the Music screen wants the parent `Apps` to do after a button press.
pub enum MusicOutcome {
    Stay,
    Leave,
    Type {
        kind: MusicTypeKind,
        title: String,
        text: String,
    },
}

#[derive(Clone, Debug)]
pub enum MusicTypeKind {
    Search,
    NewPlaylist,
    NewPlaylistWith(PathBuf),
    RenamePlaylist(String),
}

#[derive(Clone, Debug)]
enum MenuAction {
    ToggleLike(PathBuf),
    AddToPlaylist(PathBuf),
    RemoveFromPlaylist { playlist: String, index: usize },
    PlayNext(Vec<PathBuf>),
    Enqueue(Vec<PathBuf>),
    ToggleShuffle,
    CycleRepeat,
    ShuffleView(Vec<PathBuf>),
    Search,
    ClearSearch,
    NewPlaylist,
    RenamePlaylist(String),
    DeletePlaylist(String),
    CycleStatsWindow,
}

#[derive(Clone, Debug)]
enum MusicOverlay {
    Actions {
        title: String,
        items: Vec<(String, bool, MenuAction)>,
        cursor: usize,
    },
    PlaylistPicker {
        track: PathBuf,
        playlists: Vec<String>,
        cursor: usize,
    },
}

pub struct MusicScreen {
    root: PathBuf,
    pub store: MusicStore,
    pub tab: MusicTab,
    pub drill: Option<MusicDrill>,
    pub search: Option<String>,
    pub stats_window: StatsWindow,
    pub cursor: usize,
    saved_cursor: usize,
    overlay: Option<MusicOverlay>,
    note: Option<String>,
    scrobble_gen: u64,
}

impl MusicScreen {
    pub fn open(root: &Path, view: &MusicView, initial_tab: MusicTab) -> MusicScreen {
        let store = MusicStore::open(root);
        let cursor = match initial_tab {
            MusicTab::Queue => view.at.unwrap_or(0),
            MusicTab::All => view
                .playing()
                .and_then(|p| store.tracks.iter().position(|t| t.path == p))
                .unwrap_or(0),
            _ => 0,
        };
        MusicScreen {
            root: root.to_path_buf(),
            store,
            tab: initial_tab,
            drill: None,
            search: None,
            stats_window: StatsWindow::AllTime,
            cursor,
            saved_cursor: 0,
            overlay: None,
            note: None,
            scrobble_gen: view.scrobble_gen,
        }
    }

    pub fn tend(&mut self, music: Option<&Music>) {
        self.store.poll_index();
        if let Some(m) = music {
            let gen = m.view().scrobble_gen;
            if gen != self.scrobble_gen {
                self.scrobble_gen = gen;
                self.store.reload_scrobbles();
            }
        }
    }

    pub fn typed(&mut self, kind: MusicTypeKind, text: String) {
        let trimmed = text.trim().to_string();
        match kind {
            MusicTypeKind::Search => {
                if trimmed.is_empty() {
                    self.search = None;
                } else {
                    self.search = Some(trimmed);
                    self.tab = MusicTab::All;
                    self.drill = None;
                    self.cursor = 0;
                }
                self.note = None;
            }
            MusicTypeKind::NewPlaylist => match self.store.create_playlist(&trimmed) {
                Ok(name) => {
                    self.note = Some(format!("Created \"{name}\""));
                }
                Err(e) => self.note = Some(e),
            },
            MusicTypeKind::NewPlaylistWith(track) => match self.store.create_playlist(&trimmed) {
                Ok(name) => {
                    let _ = self.store.add_to_playlist(&name, &track);
                    self.note = Some(format!("Added to \"{name}\""));
                }
                Err(e) => self.note = Some(e),
            },
            MusicTypeKind::RenamePlaylist(old) => {
                match self.store.rename_playlist(&old, &trimmed) {
                    Ok(new_name) => {
                        if let Some(MusicDrill::Playlist(ref mut cur)) = self.drill {
                            if *cur == old {
                                *cur = new_name.clone();
                            }
                        }
                        self.note = Some(format!("Renamed to \"{new_name}\""));
                    }
                    Err(e) => self.note = Some(e),
                }
            }
        }
    }

    /// The song paths currently shown, when the active view is a song list.
    fn current_song_paths(&self, view: &MusicView) -> Option<Vec<PathBuf>> {
        if let Some(q) = &self.search {
            return Some(
                self.store
                    .search(q)
                    .into_iter()
                    .map(|t| t.path.clone())
                    .collect(),
            );
        }
        match (&self.tab, &self.drill) {
            (_, Some(MusicDrill::Artist(name))) => Some(
                self.store
                    .tracks_for_artist(name)
                    .into_iter()
                    .map(|t| t.path.clone())
                    .collect(),
            ),
            (_, Some(MusicDrill::Album(name))) => Some(
                self.store
                    .tracks_for_album(name)
                    .into_iter()
                    .map(|t| t.path.clone())
                    .collect(),
            ),
            (_, Some(MusicDrill::Playlist(name))) => Some(
                self.store
                    .playlist_tracks(name)
                    .into_iter()
                    .map(|t| t.path.clone())
                    .collect(),
            ),
            (MusicTab::All, None) => {
                Some(self.store.tracks.iter().map(|t| t.path.clone()).collect())
            }
            (MusicTab::Liked, None) => Some(
                self.store
                    .liked_tracks()
                    .into_iter()
                    .map(|t| t.path.clone())
                    .collect(),
            ),
            (MusicTab::Queue, None) => Some(view.queue.clone()),
            _ => None,
        }
    }

    fn row_count(&self, view: &MusicView) -> usize {
        if let Some(songs) = self.current_song_paths(view) {
            return songs.len();
        }
        match (&self.tab, &self.drill) {
            (MusicTab::Artists, None) => self.store.artists().len(),
            (MusicTab::Albums, None) => self.store.albums().len(),
            (MusicTab::Playlists, None) => 1 + self.store.all_playlists().len(),
            (MusicTab::Stats, None) => StatsSection::ALL.len(),
            (MusicTab::Stats, Some(MusicDrill::Stats(sec))) => {
                let st = self.store.stats(self.stats_window, music_store::now_unix());
                match sec {
                    StatsSection::TopArtists => st.top_artists.len(),
                    StatsSection::TopAlbums => st.top_albums.len(),
                    StatsSection::TopTracks => st.top_tracks.len(),
                    StatsSection::Recent => st.recent.len(),
                }
            }
            _ => 0,
        }
    }

    pub fn input(&mut self, btn: Btn, music: &mut Option<Music>) -> MusicOutcome {
        let view = music.as_ref().map(Music::view).unwrap_or_default();
        if self.overlay.is_some() {
            return self.overlay_input(btn, music);
        }

        if btn == Btn::B {
            self.note = None;
            if self.drill.take().is_some() {
                self.cursor = self.saved_cursor;
                return MusicOutcome::Stay;
            }
            if self.search.take().is_some() {
                self.cursor = 0;
                return MusicOutcome::Stay;
            }
            return MusicOutcome::Leave;
        }

        // Global transport controls work from every view.
        match btn {
            Btn::X => {
                if let Some(m) = music {
                    m.toggle();
                }
                return MusicOutcome::Stay;
            }
            Btn::L1 | Btn::R1 => {
                if let Some(m) = music {
                    m.skip(if btn == Btn::L1 { -1 } else { 1 });
                }
                return MusicOutcome::Stay;
            }
            Btn::Y => {
                if let Some(m) = music {
                    m.stop();
                }
                return MusicOutcome::Stay;
            }
            Btn::Select => {
                let target = self
                    .selected_track(&view)
                    .or_else(|| view.playing().map(Path::to_path_buf));
                if let Some(path) = target {
                    let liked = self.store.toggle_like(&path);
                    self.note = Some(if liked {
                        format!("Liked {}", music::name(&path))
                    } else {
                        format!("Unliked {}", music::name(&path))
                    });
                }
                return MusicOutcome::Stay;
            }
            Btn::Start => {
                self.open_context_menu(&view);
                return MusicOutcome::Stay;
            }
            _ => {}
        }

        let count = self.row_count(&view);
        if count > 0 {
            self.cursor = self.cursor.min(count - 1);
        } else {
            self.cursor = 0;
        }

        match btn {
            Btn::Up if count > 0 => {
                self.cursor = (self.cursor + count - 1) % count;
            }
            Btn::Down if count > 0 => {
                self.cursor = (self.cursor + 1) % count;
            }
            Btn::L2 if count > 0 => {
                self.cursor = self.cursor.saturating_sub(PAGE_JUMP);
            }
            Btn::R2 if count > 0 => {
                self.cursor = (self.cursor + PAGE_JUMP).min(count - 1);
            }
            Btn::Left => {
                self.note = None;
                if matches!(self.drill, Some(MusicDrill::Stats(_))) {
                    self.stats_window = self.stats_window.prev();
                    self.cursor = 0;
                } else if self.drill.is_none() && self.search.is_none() {
                    self.tab = self.tab.prev();
                    self.cursor = 0;
                } else if count > 0 {
                    self.cursor = self.cursor.saturating_sub(PAGE_JUMP);
                }
            }
            Btn::Right => {
                self.note = None;
                if matches!(self.drill, Some(MusicDrill::Stats(_))) {
                    self.stats_window = self.stats_window.next();
                    self.cursor = 0;
                } else if self.drill.is_none() && self.search.is_none() {
                    self.tab = self.tab.next();
                    self.cursor = 0;
                } else if count > 0 {
                    self.cursor = (self.cursor + PAGE_JUMP).min(count - 1);
                }
            }
            Btn::A => {
                return self.activate(&view, music);
            }
            _ => {}
        }
        MusicOutcome::Stay
    }

    fn selected_track(&self, view: &MusicView) -> Option<PathBuf> {
        if let Some(songs) = self.current_song_paths(view) {
            return songs.get(self.cursor).cloned();
        }
        if let Some(MusicDrill::Stats(sec)) = &self.drill {
            let st = self.store.stats(self.stats_window, music_store::now_unix());
            let row = match sec {
                StatsSection::TopTracks => st.top_tracks.get(self.cursor),
                StatsSection::Recent => st.recent.get(self.cursor),
                _ => None,
            };
            return row.and_then(|r| r.path.clone());
        }
        None
    }

    fn activate(&mut self, view: &MusicView, music: &mut Option<Music>) -> MusicOutcome {
        self.note = None;
        if let Some(songs) = self.current_song_paths(view) {
            if songs.is_empty() {
                return MusicOutcome::Stay;
            }
            let at = self.cursor.min(songs.len() - 1);
            let now = view.playing().map(Path::to_path_buf);
            match (music.as_mut(), songs.get(at) == now.as_ref()) {
                (Some(m), true) => m.toggle(),
                _ => {
                    let root = self.root.clone();
                    music
                        .get_or_insert_with(|| Music::spawn(root))
                        .play(songs, at);
                }
            }
            return MusicOutcome::Stay;
        }

        match (&self.tab, &self.drill) {
            (MusicTab::Artists, None) => {
                let artists = self.store.artists();
                if let Some(a) = artists.get(self.cursor) {
                    self.saved_cursor = self.cursor;
                    self.drill = Some(MusicDrill::Artist(a.name.clone()));
                    self.cursor = 0;
                }
            }
            (MusicTab::Albums, None) => {
                let albums = self.store.albums();
                if let Some(a) = albums.get(self.cursor) {
                    self.saved_cursor = self.cursor;
                    self.drill = Some(MusicDrill::Album(a.name.clone()));
                    self.cursor = 0;
                }
            }
            (MusicTab::Playlists, None) => {
                if self.cursor == 0 {
                    return MusicOutcome::Type {
                        kind: MusicTypeKind::NewPlaylist,
                        title: "New playlist".into(),
                        text: String::new(),
                    };
                }
                let playlists = self.store.all_playlists();
                if let Some(pl) = playlists.get(self.cursor - 1) {
                    self.saved_cursor = self.cursor;
                    self.drill = Some(MusicDrill::Playlist(pl.name.clone()));
                    self.cursor = 0;
                }
            }
            (MusicTab::Stats, None) => {
                if let Some(&sec) = StatsSection::ALL.get(self.cursor) {
                    self.saved_cursor = self.cursor;
                    self.drill = Some(MusicDrill::Stats(sec));
                    self.cursor = 0;
                }
            }
            (MusicTab::Stats, Some(MusicDrill::Stats(sec))) => {
                let st = self.store.stats(self.stats_window, music_store::now_unix());
                match sec {
                    StatsSection::TopArtists => {
                        if let Some(row) = st.top_artists.get(self.cursor) {
                            self.drill = Some(MusicDrill::Artist(row.name.clone()));
                            self.cursor = 0;
                        }
                    }
                    StatsSection::TopAlbums => {
                        if let Some(row) = st.top_albums.get(self.cursor) {
                            self.drill = Some(MusicDrill::Album(row.name.clone()));
                            self.cursor = 0;
                        }
                    }
                    StatsSection::TopTracks | StatsSection::Recent => {
                        let rows = match sec {
                            StatsSection::TopTracks => &st.top_tracks,
                            _ => &st.recent,
                        };
                        if let Some(path) = rows.get(self.cursor).and_then(|r| r.path.clone()) {
                            let root = self.root.clone();
                            music
                                .get_or_insert_with(|| Music::spawn(root))
                                .play(vec![path], 0);
                        }
                    }
                }
            }
            _ => {}
        }
        MusicOutcome::Stay
    }

    fn open_context_menu(&mut self, view: &MusicView) {
        let mut items: Vec<(String, bool, MenuAction)> = Vec::new();
        let shuffle_label = format!("Shuffle: {}", if view.shuffle { "On" } else { "Off" });
        let repeat_label = format!("Repeat: {}", view.repeat.label());

        if let Some(songs) = self.current_song_paths(view) {
            if let Some(path) = songs.get(self.cursor).cloned() {
                let liked = self.store.is_liked(&path);
                items.push((
                    if liked {
                        "Unlike".into()
                    } else {
                        "Like".into()
                    },
                    false,
                    MenuAction::ToggleLike(path.clone()),
                ));
                items.push((
                    "Add to playlist…".into(),
                    false,
                    MenuAction::AddToPlaylist(path.clone()),
                ));
                if let Some(MusicDrill::Playlist(pl_name)) = &self.drill {
                    let editable = self
                        .store
                        .find_playlist(pl_name)
                        .is_some_and(|p| !p.readonly);
                    if editable {
                        items.push((
                            "Remove from playlist".into(),
                            true,
                            MenuAction::RemoveFromPlaylist {
                                playlist: pl_name.clone(),
                                index: self.cursor,
                            },
                        ));
                    }
                }
                items.push((
                    "Play next".into(),
                    false,
                    MenuAction::PlayNext(vec![path.clone()]),
                ));
                items.push((
                    "Add to queue".into(),
                    false,
                    MenuAction::Enqueue(vec![path]),
                ));
            }
            if !songs.is_empty() {
                items.push((
                    "Shuffle all here".into(),
                    false,
                    MenuAction::ShuffleView(songs),
                ));
            }
        } else {
            match (&self.tab, &self.drill) {
                (MusicTab::Artists, None) => {
                    if let Some(a) = self.store.artists().get(self.cursor) {
                        let tracks: Vec<PathBuf> = self
                            .store
                            .tracks_for_artist(&a.name)
                            .into_iter()
                            .map(|t| t.path.clone())
                            .collect();
                        if !tracks.is_empty() {
                            items.push((
                                format!("Shuffle {}", a.name),
                                false,
                                MenuAction::ShuffleView(tracks.clone()),
                            ));
                            items.push((
                                "Play next".into(),
                                false,
                                MenuAction::PlayNext(tracks.clone()),
                            ));
                            items.push(("Add to queue".into(), false, MenuAction::Enqueue(tracks)));
                        }
                    }
                }
                (MusicTab::Albums, None) => {
                    if let Some(a) = self.store.albums().get(self.cursor) {
                        let tracks: Vec<PathBuf> = self
                            .store
                            .tracks_for_album(&a.name)
                            .into_iter()
                            .map(|t| t.path.clone())
                            .collect();
                        if !tracks.is_empty() {
                            items.push((
                                format!("Shuffle {}", a.name),
                                false,
                                MenuAction::ShuffleView(tracks.clone()),
                            ));
                            items.push((
                                "Play next".into(),
                                false,
                                MenuAction::PlayNext(tracks.clone()),
                            ));
                            items.push(("Add to queue".into(), false, MenuAction::Enqueue(tracks)));
                        }
                    }
                }
                (MusicTab::Playlists, None) => {
                    items.push(("New playlist…".into(), false, MenuAction::NewPlaylist));
                    if self.cursor > 0 {
                        if let Some(pl) = self.store.all_playlists().get(self.cursor - 1) {
                            let pl_name = pl.name.clone();
                            let readonly = pl.readonly;
                            let tracks: Vec<PathBuf> = self
                                .store
                                .playlist_tracks(&pl_name)
                                .into_iter()
                                .map(|t| t.path.clone())
                                .collect();
                            if !tracks.is_empty() {
                                items.push((
                                    "Shuffle playlist".into(),
                                    false,
                                    MenuAction::ShuffleView(tracks.clone()),
                                ));
                                items.push((
                                    "Add to queue".into(),
                                    false,
                                    MenuAction::Enqueue(tracks),
                                ));
                            }
                            if !readonly {
                                items.push((
                                    "Rename playlist…".into(),
                                    false,
                                    MenuAction::RenamePlaylist(pl_name.clone()),
                                ));
                                items.push((
                                    "Delete playlist".into(),
                                    true,
                                    MenuAction::DeletePlaylist(pl_name),
                                ));
                            }
                        }
                    }
                }
                (MusicTab::Stats, _) => {
                    items.push((
                        format!("Period: {}", self.stats_window.label()),
                        false,
                        MenuAction::CycleStatsWindow,
                    ));
                }
                _ => {}
            }
        }

        items.push((shuffle_label, false, MenuAction::ToggleShuffle));
        items.push((repeat_label, false, MenuAction::CycleRepeat));
        if self.search.is_some() {
            items.push(("Clear search".into(), false, MenuAction::ClearSearch));
        }
        items.push(("Search library…".into(), false, MenuAction::Search));

        self.overlay = Some(MusicOverlay::Actions {
            title: "Music".into(),
            items,
            cursor: 0,
        });
    }

    fn overlay_input(&mut self, btn: Btn, music: &mut Option<Music>) -> MusicOutcome {
        match self.overlay.take() {
            Some(MusicOverlay::Actions {
                title,
                items,
                mut cursor,
            }) => {
                let n = items.len().max(1);
                match btn {
                    Btn::B | Btn::Start => MusicOutcome::Stay,
                    Btn::Up => {
                        cursor = (cursor + n - 1) % n;
                        self.overlay = Some(MusicOverlay::Actions {
                            title,
                            items,
                            cursor,
                        });
                        MusicOutcome::Stay
                    }
                    Btn::Down => {
                        cursor = (cursor + 1) % n;
                        self.overlay = Some(MusicOverlay::Actions {
                            title,
                            items,
                            cursor,
                        });
                        MusicOutcome::Stay
                    }
                    Btn::A => {
                        let Some((_, _, action)) = items.get(cursor).cloned() else {
                            return MusicOutcome::Stay;
                        };
                        self.run_action(action, music)
                    }
                    _ => {
                        self.overlay = Some(MusicOverlay::Actions {
                            title,
                            items,
                            cursor,
                        });
                        MusicOutcome::Stay
                    }
                }
            }
            Some(MusicOverlay::PlaylistPicker {
                track,
                playlists,
                mut cursor,
            }) => {
                let n = 1 + playlists.len();
                match btn {
                    Btn::B | Btn::Start => MusicOutcome::Stay,
                    Btn::Up => {
                        cursor = (cursor + n - 1) % n;
                        self.overlay = Some(MusicOverlay::PlaylistPicker {
                            track,
                            playlists,
                            cursor,
                        });
                        MusicOutcome::Stay
                    }
                    Btn::Down => {
                        cursor = (cursor + 1) % n;
                        self.overlay = Some(MusicOverlay::PlaylistPicker {
                            track,
                            playlists,
                            cursor,
                        });
                        MusicOutcome::Stay
                    }
                    Btn::A => {
                        if cursor == 0 {
                            return MusicOutcome::Type {
                                kind: MusicTypeKind::NewPlaylistWith(track),
                                title: "New playlist".into(),
                                text: String::new(),
                            };
                        }
                        if let Some(name) = playlists.get(cursor - 1) {
                            match self.store.add_to_playlist(name, &track) {
                                Ok(true) => self.note = Some(format!("Added to \"{name}\"")),
                                Ok(false) => self.note = Some(format!("Already in \"{name}\"")),
                                Err(e) => self.note = Some(e),
                            }
                        }
                        MusicOutcome::Stay
                    }
                    _ => {
                        self.overlay = Some(MusicOverlay::PlaylistPicker {
                            track,
                            playlists,
                            cursor,
                        });
                        MusicOutcome::Stay
                    }
                }
            }
            None => MusicOutcome::Stay,
        }
    }

    fn run_action(&mut self, action: MenuAction, music: &mut Option<Music>) -> MusicOutcome {
        let root = self.root.clone();
        match action {
            MenuAction::ToggleLike(path) => {
                let liked = self.store.toggle_like(&path);
                self.note = Some(if liked {
                    format!("Liked {}", music::name(&path))
                } else {
                    format!("Unliked {}", music::name(&path))
                });
            }
            MenuAction::AddToPlaylist(track) => {
                let playlists: Vec<String> = self
                    .store
                    .user_playlists()
                    .iter()
                    .map(|p| p.name.clone())
                    .collect();
                self.overlay = Some(MusicOverlay::PlaylistPicker {
                    track,
                    playlists,
                    cursor: 0,
                });
            }
            MenuAction::RemoveFromPlaylist { playlist, index } => {
                match self.store.remove_from_playlist(&playlist, index) {
                    Ok(()) => self.note = Some("Removed from playlist".into()),
                    Err(e) => self.note = Some(e),
                }
            }
            MenuAction::PlayNext(tracks) => {
                let n = tracks.len();
                music
                    .get_or_insert_with(|| Music::spawn(root))
                    .play_next(tracks);
                self.note = Some(if n == 1 {
                    "Playing next".into()
                } else {
                    format!("{n} songs playing next")
                });
            }
            MenuAction::Enqueue(tracks) => {
                let n = tracks.len();
                music
                    .get_or_insert_with(|| Music::spawn(root))
                    .enqueue(tracks);
                self.note = Some(if n == 1 {
                    "Added to queue".into()
                } else {
                    format!("Added {n} songs to queue")
                });
            }
            MenuAction::ToggleShuffle => {
                let on = music
                    .get_or_insert_with(|| Music::spawn(root))
                    .toggle_shuffle();
                self.note = Some(format!("Shuffle {}", if on { "on" } else { "off" }));
            }
            MenuAction::CycleRepeat => {
                let mode = music
                    .get_or_insert_with(|| Music::spawn(root))
                    .cycle_repeat();
                self.note = Some(format!("Repeat: {}", mode.label()));
            }
            MenuAction::ShuffleView(tracks) => {
                music
                    .get_or_insert_with(|| Music::spawn(root))
                    .play_shuffled(tracks);
                self.note = Some("Shuffling".into());
            }
            MenuAction::Search => {
                return MusicOutcome::Type {
                    kind: MusicTypeKind::Search,
                    title: "Search music".into(),
                    text: self.search.clone().unwrap_or_default(),
                };
            }
            MenuAction::ClearSearch => {
                self.search = None;
                self.cursor = 0;
                self.note = None;
            }
            MenuAction::NewPlaylist => {
                return MusicOutcome::Type {
                    kind: MusicTypeKind::NewPlaylist,
                    title: "New playlist".into(),
                    text: String::new(),
                };
            }
            MenuAction::RenamePlaylist(old) => {
                return MusicOutcome::Type {
                    kind: MusicTypeKind::RenamePlaylist(old.clone()),
                    title: "Rename playlist".into(),
                    text: old,
                };
            }
            MenuAction::DeletePlaylist(name) => match self.store.delete_playlist(&name) {
                Ok(()) => {
                    self.cursor = self.cursor.saturating_sub(1);
                    self.note = Some(format!("Deleted \"{name}\""));
                }
                Err(e) => self.note = Some(e),
            },
            MenuAction::CycleStatsWindow => {
                self.stats_window = self.stats_window.next();
                self.cursor = 0;
            }
        }
        MusicOutcome::Stay
    }

    pub fn page(&self, view: &MusicView) -> MusicPage {
        let playing = view.playing().map(Path::to_path_buf);
        let loaded = playing.is_some();
        let liked = playing.as_deref().is_some_and(|p| self.store.is_liked(p));
        let title = if view.title.is_empty() {
            playing.as_deref().map(music::name).unwrap_or_default()
        } else {
            view.title.clone()
        };

        let (back, heading, stats_header, tracks, now, empty_msg) = self.build_view(view, &playing);

        let status = match (&view.error, &self.note, tracks.is_empty()) {
            (Some(e), _, _) => e.clone(),
            (None, Some(n), _) => n.clone(),
            (None, None, true) => empty_msg,
            (None, None, false) if self.store.indexing => "Indexing library…".into(),
            (None, None, false) => String::new(),
        };

        let menu = self.overlay.as_ref().map(|ov| match ov {
            MusicOverlay::Actions {
                title,
                items,
                cursor,
            } => Menu {
                title: title.clone(),
                rows: items
                    .iter()
                    .map(|(label, danger, _)| MenuRow {
                        label: label.clone(),
                        danger: *danger,
                    })
                    .collect(),
                cursor: *cursor,
            },
            MusicOverlay::PlaylistPicker {
                playlists, cursor, ..
            } => {
                let mut rows = vec![MenuRow {
                    label: "New playlist…".into(),
                    danger: false,
                }];
                rows.extend(playlists.iter().map(|name| MenuRow {
                    label: name.clone(),
                    danger: false,
                }));
                Menu {
                    title: "Add to playlist".into(),
                    rows,
                    cursor: *cursor,
                }
            }
        });

        let a_label = match (&self.tab, &self.drill, &self.search) {
            (_, None, None)
                if matches!(
                    self.tab,
                    MusicTab::Artists | MusicTab::Albums | MusicTab::Playlists | MusicTab::Stats
                ) =>
            {
                "Open"
            }
            _ => "Play",
        };

        MusicPage {
            title,
            artist: view.artist.clone(),
            cover: view.cover.clone(),
            secs: view.secs,
            total: view.total,
            loaded,
            paused: view.paused,
            shuffle: view.shuffle,
            repeat: match view.repeat {
                RepeatMode::Off => MusicRepeat::Off,
                RepeatMode::All => MusicRepeat::All,
                RepeatMode::One => MusicRepeat::One,
            },
            liked,
            tabs: MusicTab::ALL.iter().map(|t| t.label().into()).collect(),
            tab: self.tab.index(),
            back,
            heading,
            stats_header,
            cursor: self.cursor.min(tracks.len().saturating_sub(1)),
            tracks,
            now,
            status,
            menu,
            legends: vec![
                Legend::new(ButtonLegend::L1, "Previous"),
                Legend::new(ButtonLegend::R1, "Next"),
                Legend::new(ButtonLegend::A, a_label),
                Legend::new(
                    ButtonLegend::X,
                    if view.paused { "Resume" } else { "Pause" },
                ),
                Legend::new(ButtonLegend::Y, "Stop"),
                Legend::new(ButtonLegend::Select, "Like"),
                Legend::new(ButtonLegend::Start, "More"),
            ],
        }
    }

    fn build_view(
        &self,
        view: &MusicView,
        playing: &Option<PathBuf>,
    ) -> (
        Option<String>,
        String,
        Option<MusicStatsSummary>,
        Vec<MusicTrack>,
        Option<usize>,
        String,
    ) {
        if let Some(q) = &self.search {
            let entries = self.store.search(q);
            let now = playing
                .as_ref()
                .and_then(|p| entries.iter().position(|t| &t.path == p));
            let rows = entries
                .iter()
                .map(|t| MusicTrack {
                    name: t.title.clone(),
                    album: t.display_artist_album(),
                    liked: self.store.is_liked(&t.path),
                    kind: MusicRowKind::Song,
                    bar: 0.0,
                })
                .collect();
            return (
                Some("Clear".into()),
                format!("Search: {q}"),
                None,
                rows,
                now,
                format!("No songs match \"{q}\""),
            );
        }

        if let Some(drill) = &self.drill {
            match drill {
                MusicDrill::Artist(name) => {
                    let entries = self.store.tracks_for_artist(name);
                    let now = playing
                        .as_ref()
                        .and_then(|p| entries.iter().position(|t| &t.path == p));
                    let rows = entries
                        .iter()
                        .map(|t| MusicTrack {
                            name: t.title.clone(),
                            album: t.album.clone(),
                            liked: self.store.is_liked(&t.path),
                            kind: MusicRowKind::Song,
                            bar: 0.0,
                        })
                        .collect();
                    return (
                        Some("Artists".into()),
                        name.clone(),
                        None,
                        rows,
                        now,
                        "No songs by this artist".into(),
                    );
                }
                MusicDrill::Album(name) => {
                    let entries = self.store.tracks_for_album(name);
                    let now = playing
                        .as_ref()
                        .and_then(|p| entries.iter().position(|t| &t.path == p));
                    let rows = entries
                        .iter()
                        .map(|t| MusicTrack {
                            name: t.title.clone(),
                            album: t.artist.clone(),
                            liked: self.store.is_liked(&t.path),
                            kind: MusicRowKind::Song,
                            bar: 0.0,
                        })
                        .collect();
                    return (
                        Some("Albums".into()),
                        name.clone(),
                        None,
                        rows,
                        now,
                        "No songs in this album".into(),
                    );
                }
                MusicDrill::Playlist(name) => {
                    let entries = self.store.playlist_tracks(name);
                    let now = playing
                        .as_ref()
                        .and_then(|p| entries.iter().position(|t| &t.path == p));
                    let rows = entries
                        .iter()
                        .map(|t| MusicTrack {
                            name: t.title.clone(),
                            album: t.display_artist_album(),
                            liked: self.store.is_liked(&t.path),
                            kind: MusicRowKind::Song,
                            bar: 0.0,
                        })
                        .collect();
                    return (
                        Some("Playlists".into()),
                        name.clone(),
                        None,
                        rows,
                        now,
                        "Empty playlist · Press Start on a song to add".into(),
                    );
                }
                MusicDrill::Stats(sec) => {
                    let st = self.store.stats(self.stats_window, music_store::now_unix());
                    let summary = MusicStatsSummary {
                        window: self.stats_window.label().into(),
                        plays: st.total_plays.to_string(),
                        time: music_store::format_duration(st.total_secs),
                        artists: st.unique_artists.to_string(),
                        tracks: st.unique_tracks.to_string(),
                    };
                    let src = match sec {
                        StatsSection::TopArtists => &st.top_artists,
                        StatsSection::TopAlbums => &st.top_albums,
                        StatsSection::TopTracks => &st.top_tracks,
                        StatsSection::Recent => &st.recent,
                    };
                    let rows = src
                        .iter()
                        .map(|r| MusicTrack {
                            name: r.name.clone(),
                            album: if r.detail.is_empty() {
                                r.value.clone()
                            } else {
                                format!("{} · {}", r.detail, r.value)
                            },
                            liked: r.path.as_deref().is_some_and(|p| self.store.is_liked(p)),
                            kind: MusicRowKind::Stat,
                            bar: r.fraction,
                        })
                        .collect();
                    return (
                        Some("Stats".into()),
                        format!("{} · {}", sec.label(), self.stats_window.label()),
                        Some(summary),
                        rows,
                        None,
                        "Listen to some music to build your stats".into(),
                    );
                }
            }
        }

        match self.tab {
            MusicTab::All => {
                let now = playing
                    .as_ref()
                    .and_then(|p| self.store.tracks.iter().position(|t| &t.path == p));
                let rows = self
                    .store
                    .tracks
                    .iter()
                    .map(|t| MusicTrack {
                        name: t.title.clone(),
                        album: t.display_artist_album(),
                        liked: self.store.is_liked(&t.path),
                        kind: MusicRowKind::Song,
                        bar: 0.0,
                    })
                    .collect();
                (
                    None,
                    "All music".into(),
                    None,
                    rows,
                    now,
                    format!("Put music in {}", music::DIR),
                )
            }
            MusicTab::Artists => {
                let rows = self
                    .store
                    .artists()
                    .into_iter()
                    .map(|a| MusicTrack {
                        name: a.name,
                        album: if a.songs == 1 {
                            "1 song".into()
                        } else {
                            format!("{} songs", a.songs)
                        },
                        liked: false,
                        kind: MusicRowKind::Artist,
                        bar: 0.0,
                    })
                    .collect();
                (
                    None,
                    "Artists".into(),
                    None,
                    rows,
                    None,
                    format!("Put music in {}", music::DIR),
                )
            }
            MusicTab::Albums => {
                let rows = self
                    .store
                    .albums()
                    .into_iter()
                    .map(|a| MusicTrack {
                        name: a.name,
                        album: if a.artist.is_empty() {
                            format!("{} songs", a.songs)
                        } else {
                            format!("{} · {}", a.artist, a.songs)
                        },
                        liked: false,
                        kind: MusicRowKind::Album,
                        bar: 0.0,
                    })
                    .collect();
                (
                    None,
                    "Albums".into(),
                    None,
                    rows,
                    None,
                    format!("Put music in {}", music::DIR),
                )
            }
            MusicTab::Liked => {
                let entries = self.store.liked_tracks();
                let now = playing
                    .as_ref()
                    .and_then(|p| entries.iter().position(|t| &t.path == p));
                let rows = entries
                    .iter()
                    .map(|t| MusicTrack {
                        name: t.title.clone(),
                        album: t.display_artist_album(),
                        liked: true,
                        kind: MusicRowKind::Song,
                        bar: 0.0,
                    })
                    .collect();
                (
                    None,
                    "Liked songs".into(),
                    None,
                    rows,
                    now,
                    "Press Select on any song to like it".into(),
                )
            }
            MusicTab::Playlists => {
                let mut rows = vec![MusicTrack {
                    name: "New playlist…".into(),
                    album: String::new(),
                    liked: false,
                    kind: MusicRowKind::Action,
                    bar: 0.0,
                }];
                for pl in self.store.all_playlists() {
                    let count = self.store.playlist_tracks(&pl.name).len();
                    rows.push(MusicTrack {
                        name: pl.name.clone(),
                        album: if count == 1 {
                            "1 song".into()
                        } else {
                            format!("{count} songs")
                        },
                        liked: false,
                        kind: MusicRowKind::Playlist,
                        bar: 0.0,
                    });
                }
                (None, "Playlists".into(), None, rows, None, String::new())
            }
            MusicTab::Queue => {
                let rows = view
                    .queue
                    .iter()
                    .map(|p| {
                        let (name, album) = match self.store.track_for_path(p) {
                            Some(t) => (t.title.clone(), t.display_artist_album()),
                            None => (music::name(p), music::album(&self.root, p)),
                        };
                        MusicTrack {
                            name,
                            album,
                            liked: self.store.is_liked(p),
                            kind: MusicRowKind::Song,
                            bar: 0.0,
                        }
                    })
                    .collect();
                (
                    None,
                    "Up next".into(),
                    None,
                    rows,
                    view.at,
                    "Nothing queued yet".into(),
                )
            }
            MusicTab::Stats => {
                let st = self.store.stats(self.stats_window, music_store::now_unix());
                let summary = MusicStatsSummary {
                    window: self.stats_window.label().into(),
                    plays: st.total_plays.to_string(),
                    time: music_store::format_duration(st.total_secs),
                    artists: st.unique_artists.to_string(),
                    tracks: st.unique_tracks.to_string(),
                };
                let rows = StatsSection::ALL
                    .iter()
                    .map(|&sec| {
                        let preview = match sec {
                            StatsSection::TopArtists => st.top_artists.first(),
                            StatsSection::TopAlbums => st.top_albums.first(),
                            StatsSection::TopTracks => st.top_tracks.first(),
                            StatsSection::Recent => st.recent.first(),
                        }
                        .map(|r| r.name.clone())
                        .unwrap_or_else(|| "No plays yet".into());
                        MusicTrack {
                            name: sec.label().into(),
                            album: preview,
                            liked: false,
                            kind: MusicRowKind::Playlist,
                            bar: 0.0,
                        }
                    })
                    .collect();
                (
                    None,
                    format!("Listening stats · {}", self.stats_window.label()),
                    Some(summary),
                    rows,
                    None,
                    "Listen to some music to build your stats".into(),
                )
            }
        }
    }
}
