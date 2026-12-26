//! The built-in apps' own screens: a file manager, a gallery and its viewer, a library of books
//! and its reader, and a music player. Each fills the screen as a game does, drawn whole each
//! time what it shows changes, on one desk of dark cloth: files as lines or icons, pictures as
//! prints, books as paper, and music as a record out of its sleeve.

mod files;
mod gallery;
mod library;
mod music;
mod skin;
pub mod stick_led;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use crate::list_page::{ListIcon, LIST_H, LIST_W};
use crate::page::{label_into, legends_into, over, Legend, DIM, INK, LIT, LIT_INK};
use crate::plate::UndoFace;
use crate::text;

const W: u32 = LIST_W;
const H: u32 = LIST_H;

type Rect = (u32, u32, u32, u32);

/// Each app's colour.
pub const FILES_ACCENT: [u8; 3] = [0xf0, 0xa2, 0x3a];
pub const GALLERY_ACCENT: [u8; 3] = [0x4c, 0xa8, 0xf0];
pub const MUSIC_ACCENT: [u8; 3] = [0xe8, 0x47, 0x3f];
pub const BROWSER_ACCENT: [u8; 3] = [0x2f, 0xa8, 0xb8];
pub const BOOKS_ACCENT: [u8; 3] = [0x5f, 0xc8, 0x7a];
pub const MANUALS_ACCENT: [u8; 3] = [0xa8, 0x80, 0xf0];

/// The apps' icons, from the symbols font.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Glyph {
    Folder,
    FolderOpen,
    File,
    Picture,
    Video,
    Audio,
    Text,
    Pdf,
    Book,
    Script,
    Archive,
    Game,
    Play,
    Pause,
    Next,
    Previous,
    Card,
    Copy,
    Cut,
    Paste,
    Delete,
    Rename,
    NewFolder,
    Album,
    Check,
    Chevron,
    PlayCircle,
    Film,
    Pictures,
    Music,
    Shelf,
    UpFolder,
    Alert,
    Close,
    Globe,
}

impl Glyph {
    pub(crate) fn char(self) -> char {
        match self {
            Glyph::Folder => '\u{f024b}',
            Glyph::FolderOpen => '\u{f0770}',
            Glyph::File => '\u{f0214}',
            Glyph::Picture => '\u{f02e9}',
            Glyph::Video => '\u{f022b}',
            Glyph::Audio => '\u{f0223}',
            Glyph::Text => '\u{f0219}',
            Glyph::Pdf => '\u{f0226}',
            Glyph::Book => '\u{f05da}',
            Glyph::Script => '\u{f018d}',
            Glyph::Archive => '\u{f05c4}',
            Glyph::Game => '\u{f0297}',
            Glyph::Play => '\u{f040a}',
            Glyph::Pause => '\u{f03e4}',
            Glyph::Next => '\u{f04ad}',
            Glyph::Previous => '\u{f04ae}',
            Glyph::Card => '\u{f0479}',
            Glyph::Copy => '\u{f018f}',
            Glyph::Cut => '\u{f0190}',
            Glyph::Paste => '\u{f0192}',
            Glyph::Delete => '\u{f01b4}',
            Glyph::Rename => '\u{f03eb}',
            Glyph::NewFolder => '\u{f0257}',
            Glyph::Album => '\u{f0025}',
            Glyph::Check => '\u{f012c}',
            Glyph::Chevron => '\u{f0142}',
            Glyph::PlayCircle => '\u{f040c}',
            Glyph::Film => '\u{f0230}',
            Glyph::Pictures => '\u{f02f9}',
            Glyph::Music => '\u{f075a}',
            Glyph::Shelf => '\u{f125f}',
            Glyph::UpFolder => '\u{f19f0}',
            Glyph::Alert => '\u{f05d6}',
            Glyph::Close => '\u{f0156}',
            Glyph::Globe => '\u{f059f}',
        }
    }
}

/// What a file is, for its icon and its colour.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum FileIcon {
    Folder,
    Picture,
    Video,
    Audio,
    Text,
    Pdf,
    Book,
    Script,
    Archive,
    Game,
    #[default]
    Other,
}

impl FileIcon {
    pub fn glyph(self) -> Glyph {
        match self {
            FileIcon::Folder => Glyph::Folder,
            FileIcon::Picture => Glyph::Picture,
            FileIcon::Video => Glyph::Video,
            FileIcon::Audio => Glyph::Audio,
            FileIcon::Text => Glyph::Text,
            FileIcon::Pdf => Glyph::Pdf,
            FileIcon::Book => Glyph::Book,
            FileIcon::Script => Glyph::Script,
            FileIcon::Archive => Glyph::Archive,
            FileIcon::Game => Glyph::Game,
            FileIcon::Other => Glyph::File,
        }
    }

    pub fn tint(self) -> [u8; 3] {
        match self {
            FileIcon::Folder => FILES_ACCENT,
            FileIcon::Picture => GALLERY_ACCENT,
            FileIcon::Video => [0xb0, 0x88, 0xf0],
            FileIcon::Audio => MUSIC_ACCENT,
            FileIcon::Text => [0x9a, 0xb0, 0xc8],
            FileIcon::Pdf => [0xf0, 0x64, 0x54],
            FileIcon::Book => BOOKS_ACCENT,
            FileIcon::Script => [0xb8, 0xe0, 0x50],
            FileIcon::Archive => [0xd8, 0xc0, 0x80],
            FileIcon::Game => [0xf0, 0x80, 0xb8],
            FileIcon::Other => [0x9a, 0x9a, 0xa4],
        }
    }
}

/// A row of the file manager.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct FileRow {
    pub name: String,
    pub icon: FileIcon,
    /// "1.2 MB", or how many things a folder holds.
    pub size: String,
    pub date: String,
    /// Cut, waiting to be pasted somewhere else.
    pub faded: bool,
    /// A picture's own file, shown small in place of its icon in the grid.
    pub picture: Option<PathBuf>,
}

/// What can be done with the file picked, as a menu beside it.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Menu {
    /// The file's name, over the buttons.
    pub title: String,
    /// Only what can be done here, in order.
    pub rows: Vec<MenuRow>,
    pub cursor: usize,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MenuRow {
    pub label: String,
    /// Drawn red: it cannot be undone.
    pub danger: bool,
}

/// A box over the page asking before something is done, or showing it being done.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Dialog {
    pub title: String,
    pub body: String,
    /// How far along, for one under way.
    pub progress: Option<f32>,
    pub legends: Vec<Legend>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct FilesPage {
    /// The way down to the folder from the app's top, the folder last; B goes back up one, or
    /// ejects the app at the top.
    pub crumbs: Vec<String>,
    /// Laid out as icons in a grid, rather than a list with columns.
    pub grid: bool,
    pub rows: Vec<FileRow>,
    pub cursor: usize,
    /// In the status bar: the room left, or what was copied.
    pub status: String,
    /// How many things are here.
    pub meta: String,
    pub legends: Vec<Legend>,
    pub menu: Option<Menu>,
    pub dialog: Option<Dialog>,
}

/// A tile of the gallery or the library: a picture to show on it, or else its icon.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Tile {
    pub name: String,
    pub icon: FileIcon,
    pub picture: Option<PathBuf>,
    /// Under a book: its kind and how far into it.
    pub detail: String,
    /// How much of a book has been read.
    pub read: Option<u8>,
    /// A book's first lines, set on its page when it has no cover to show.
    pub lines: Vec<String>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct GalleryPage {
    pub title: String,
    pub back: Option<String>,
    pub meta: String,
    pub tiles: Vec<Tile>,
    pub cursor: usize,
    pub status: String,
    pub legends: Vec<Legend>,
}

/// A picture on its own, as large as the screen allows.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct ViewerPage {
    pub name: String,
    pub path: PathBuf,
    /// The album B goes back to.
    pub back: String,
    /// Which of how many: "2 of 3".
    pub place: String,
    /// The bars over the picture; A hides them.
    pub chrome: bool,
    /// Said instead of the picture, for one that will not show.
    pub error: Option<String>,
    pub legends: Vec<Legend>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct LibraryPage {
    pub title: String,
    pub back: Option<String>,
    pub accent: [u8; 3],
    pub meta: String,
    pub tiles: Vec<Tile>,
    pub cursor: usize,
    pub status: String,
    pub legends: Vec<Legend>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct ReaderPage {
    pub title: String,
    pub accent: [u8; 3],
    pub page: usize,
    pub pages: usize,
    /// A page of text, or the picture of a PDF's page, or why it will not show.
    pub lines: Vec<String>,
    pub picture: Option<PathBuf>,
    pub error: Option<String>,
    pub legends: Vec<Legend>,
}

/// A track's cover: from the file itself, or a picture beside it.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Cover {
    Bytes(Arc<Vec<u8>>),
    File(PathBuf),
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum MusicRepeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum MusicRowKind {
    #[default]
    Song,
    Artist,
    Album,
    Playlist,
    Action,
    Stat,
}

/// Summary strip shown at the top of the Last.fm-like Stats view.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct MusicStatsSummary {
    pub window: String,
    pub plays: String,
    pub time: String,
    pub artists: String,
    pub tracks: String,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct MusicPage {
    pub title: String,
    pub artist: String,
    pub cover: Option<Cover>,
    pub secs: u32,
    pub total: Option<u32>,
    /// Whether a track is in, and whether it is going.
    pub loaded: bool,
    pub paused: bool,
    pub shuffle: bool,
    pub repeat: MusicRepeat,
    /// Whether the currently playing track is liked.
    pub liked: bool,
    /// Top-level views across the right pane ("All", "Artists", "Albums", "Liked", "Playlists", "Queue", "Stats").
    pub tabs: Vec<String>,
    pub tab: usize,
    /// Breadcrumb back label when drilled into an artist, album, playlist, or search.
    pub back: Option<String>,
    /// The heading over the tracks: "All music", artist/album/playlist name, or "Search: ...".
    pub heading: String,
    /// Optional Last.fm-style stats summary strip above the list.
    pub stats_header: Option<MusicStatsSummary>,
    pub tracks: Vec<MusicTrack>,
    /// The one playing among them.
    pub now: Option<usize>,
    pub cursor: usize,
    /// What went wrong, or where to put music for a player with none.
    pub status: String,
    /// Context menu or playlist picker overlay.
    pub menu: Option<Menu>,
    pub legends: Vec<Legend>,
}

/// One row in the music player's right-hand list (song, artist, album, playlist, or stat).
#[derive(Clone, PartialEq, Debug, Default)]
pub struct MusicTrack {
    pub name: String,
    /// Right-aligned secondary text: album, artist, song count, or play count.
    pub album: String,
    pub liked: bool,
    pub kind: MusicRowKind,
    /// Optional proportional bar (0.0..=1.0) for Last.fm-style stat rows.
    pub bar: f32,
}

/// One game's row on the Playtime screen.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct PlaytimeRow {
    /// Short system badge: "GBA", "PS", "SNES", used as a fallback when the cart has no icon.
    pub system: String,
    /// Clean game title.
    pub name: String,
    /// Formatted duration: "14h 32m", "45m".
    pub duration: String,
    /// Secondary detail: "12 plays · Today".
    pub detail: String,
    /// Share of the most-played game, 0.0..=1.0.
    pub share: f32,
    /// The game's cart, card or disc with its label, shrunk like Search's rows.
    pub icon: Option<ListIcon>,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct PlaytimePage {
    /// Header right-hand sort label: "Most played", "Recent", "A-Z".
    pub sort: String,
    /// Summary bar left: e.g. "Total 18h 42m · 12 games · 64 plays".
    pub summary: String,
    /// Summary bar right: RetroShelf status badge when linked.
    pub sync_badge: String,
    pub rows: Vec<PlaytimeRow>,
    pub cursor: usize,
    pub status: String,
    pub legends: Vec<Legend>,
}

/// What a video shows over its picture while a button has been pressed lately, or it is paused.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct VideoOsd {
    pub title: String,
    pub secs: u32,
    pub total: Option<u32>,
    pub paused: bool,
    pub legends: Vec<Legend>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum StickLedScreen {
    Picker {
        heading: String,
        hue: u16,
        sat: u8,
        val: u8,
        cursor: usize,
    },
    Sequence {
        stops: Vec<[u8; 3]>,
        cursor: usize,
    },
}

#[derive(Clone, PartialEq, Debug)]
pub struct StickLedPage {
    pub back: Option<String>,
    pub screen: StickLedScreen,
    pub legends: Vec<Legend>,
}

#[derive(Clone, PartialEq, Debug)]
pub enum AppPage {
    Files(FilesPage),
    Gallery(GalleryPage),
    Viewer(ViewerPage),
    Library(LibraryPage),
    Reader(ReaderPage),
    Music(MusicPage),
    Playtime(PlaytimePage),
    StickLed(StickLedPage),
}

impl AppPage {
    /// The page as a window over the menus' wallpaper.
    pub fn face(&self) -> UndoFace {
        match self {
            AppPage::Playtime(p) => {
                let mut s = Sheet::new(W, H);
                p.draw(&mut s);
                s.face()
            }
            _ => self.screen(W, H),
        }
    }

    /// The page filling a screen `w` by `h`, as an app shows it.
    pub fn screen(&self, w: u32, h: u32) -> UndoFace {
        let mut s = Sheet::new(w, h);
        s.tight = true;
        match self {
            AppPage::Files(p) => p.draw(&mut s),
            AppPage::Gallery(p) => p.draw(&mut s),
            AppPage::Viewer(p) => p.draw(&mut s),
            AppPage::Library(p) => p.draw(&mut s),
            AppPage::Reader(p) => p.draw(&mut s),
            AppPage::Music(p) => p.draw(&mut s),
            AppPage::Playtime(_) => return self.face(),
            AppPage::StickLed(p) => p.draw(&mut s),
        }
        s.face()
    }
}

/// How a reader's page of text is set, for the Reader to cut a book into pages.
pub const READER_PX: f32 = 20.0;
const READER_LINE_H: u32 = 28;
const READER_HEAD: u32 = 52;
const READER_FOOT: u32 = 60;
const READER_MARGIN: u32 = 56;
pub const READER_TEXT_W: u32 = slot_gfx::OUT_W - 2 * READER_MARGIN;

/// `text` in lines a reader's page wide.
pub fn wrap_reader(text: &str) -> Vec<String> {
    match text::label_font() {
        Some(font) => text::wrap_as_written(font, text, READER_TEXT_W as f32 - 4.0, READER_PX),
        None => text.lines().map(str::to_string).collect(),
    }
}

/// How many lines of a book a screen `h` tall shows at once.
pub fn reader_lines(h: u32) -> usize {
    (h.saturating_sub(READER_HEAD + READER_FOOT) / READER_LINE_H).max(1) as usize
}

/// The room a PDF's page is drawn to fit on a screen `w` by `h`.
pub fn reader_page(w: u32, h: u32) -> (u32, u32) {
    (
        w.saturating_sub(48).max(1),
        h.saturating_sub(READER_HEAD + READER_FOOT).max(1),
    )
}

/// How many rows of files a screen `h` tall lists at once.
pub fn files_rows(h: u32) -> usize {
    files::rows(h)
}

/// The file manager's columns and rows of icons on a screen `w` by `h`.
pub fn files_grid(w: u32, h: u32) -> (usize, usize) {
    files::grid(w, h)
}

/// The gallery's columns and rows of pictures on a screen `w` by `h`.
pub fn gallery_grid(w: u32, h: u32) -> (usize, usize) {
    gallery::grid(w, h)
}

/// The library's books to a shelf, and its shelves, on a screen `w` by `h`.
pub fn library_grid(w: u32, h: u32) -> (usize, usize) {
    library::grid(w, h)
}

pub use gallery::video_osd;

/// The first of `count` things in view, `shown` at a time, keeping `cursor` in view and as near
/// the middle as the ends allow; in steps of `step`, for a grid's rows.
fn first_shown(count: usize, cursor: usize, shown: usize, step: usize) -> usize {
    let (rows, at, shown_rows) = (count.div_ceil(step), cursor / step, shown / step);
    if rows <= shown_rows {
        return 0;
    }
    at.saturating_sub(shown_rows.saturating_sub(1) / 2)
        .min(rows - shown_rows)
        * step
}

// Drawn on the same transparent 680x440 ground, typography and highlight bar as ListPage, so
// Playtime belongs alongside Settings, RetroShelf and Wi-Fi instead of in a window of its own.
const PLAYTIME_TITLE_H: u32 = 32;
const PLAYTIME_STATUS_Y: u32 = 34;
const PLAYTIME_STATUS_H: u32 = 26;
const PLAYTIME_ROWS_Y: u32 = 68;
const PLAYTIME_ROW_H: u32 = 52;
pub const PLAYTIME_ROWS: usize = 6;
const PLAYTIME_HINTS_H: u32 = 40;
const PLAYTIME_PAD: u32 = 18;
const PLAYTIME_ICON_BOX: u32 = 52;

const LIT_DIM: [u8; 4] = [0x5a, 0x56, 0x52, 0xff];
const TAG_BG: [u8; 4] = [0xf6, 0xf4, 0xef, 0x1a];
const TAG_LIT_BG: [u8; 4] = [0x1a, 0x18, 0x16, 0x18];
const METER_TRACK: [u8; 4] = [0xf6, 0xf4, 0xef, 0x24];
const METER_FILL: [u8; 4] = [0xf6, 0xf4, 0xef, 0xd8];
const METER_LIT_TRACK: [u8; 4] = [0x1a, 0x18, 0x16, 0x22];

impl PlaytimePage {
    pub fn first_shown(&self) -> usize {
        first_shown(self.rows.len(), self.cursor, PLAYTIME_ROWS, 1)
    }

    fn draw(&self, s: &mut Sheet) {
        let title = match self.sort.is_empty() {
            true => "Playtime".to_string(),
            false => format!("Playtime \u{b7} {}", self.sort),
        };
        label_into(
            &mut s.px,
            W,
            (0, 0, W, PLAYTIME_TITLE_H),
            &title,
            DIM,
            20.0,
            true,
        );
        let subtitle = match self.sync_badge.is_empty() {
            true => self.summary.clone(),
            false => format!("{} \u{b7} {}", self.summary, self.sync_badge),
        };
        label_into(
            &mut s.px,
            W,
            (0, PLAYTIME_STATUS_Y, W, PLAYTIME_STATUS_H),
            &subtitle,
            INK,
            18.0,
            false,
        );

        if self.rows.is_empty() {
            label_into(
                &mut s.px,
                W,
                (0, 184, W, 28),
                "No playtime recorded yet",
                INK,
                18.0,
                false,
            );
            label_into(
                &mut s.px,
                W,
                (0, 214, W, 24),
                "Play any game to start tracking",
                DIM,
                15.0,
                false,
            );
        }

        let first = self.first_shown();
        for (slot, (at, row)) in self
            .rows
            .iter()
            .enumerate()
            .skip(first)
            .take(PLAYTIME_ROWS)
            .enumerate()
        {
            let y = PLAYTIME_ROWS_Y + slot as u32 * PLAYTIME_ROW_H;
            let lit = at == self.cursor;
            if lit {
                s.round((0, y + 3, W, PLAYTIME_ROW_H - 6), 8, LIT);
            }
            let (ink, sub, tag_bg, tag_ink, track, fill) = match lit {
                true => (
                    LIT_INK,
                    LIT_DIM,
                    TAG_LIT_BG,
                    LIT_INK,
                    METER_LIT_TRACK,
                    LIT_INK,
                ),
                false => (INK, DIM, TAG_BG, DIM, METER_TRACK, METER_FILL),
            };
            if let Some(icon) = &row.icon {
                let x = PLAYTIME_PAD + (PLAYTIME_ICON_BOX - icon.w) / 2;
                let iy = y + (PLAYTIME_ROW_H - icon.h) / 2;
                over(&mut s.px, W, &icon.rgba, icon.w, icon.h, x, iy);
            } else {
                s.round((PLAYTIME_PAD, y + 14, PLAYTIME_ICON_BOX, 24), 5, tag_bg);
                s.text(
                    (PLAYTIME_PAD, y + 14, PLAYTIME_ICON_BOX, 24),
                    &row.system,
                    tag_ink,
                    12.0,
                    Align::Centre,
                );
            }

            let name_x = PLAYTIME_PAD + PLAYTIME_ICON_BOX + 12;
            let right_w = 198;
            let right_x = W - PLAYTIME_PAD - right_w;
            let name_w = right_x - name_x - 10;
            s.text(
                (name_x, y + 6, name_w, 24),
                &row.name,
                ink,
                19.0,
                Align::Left,
            );
            s.text(
                (right_x, y + 6, right_w, 24),
                &row.duration,
                ink,
                18.0,
                Align::Right,
            );

            // Share of the most-played game, as a clean monochrome pill meter matching About.
            let bar_w = name_w.min(320);
            let bar_h = 4;
            let bar_y = y + 36;
            s.round((name_x, bar_y, bar_w, bar_h), bar_h / 2, track);
            let filled = (bar_w as f32 * row.share.clamp(0.0, 1.0)).round() as u32;
            if row.share > 0.0 {
                s.round((name_x, bar_y, filled.max(bar_h), bar_h), bar_h / 2, fill);
            }
            if !row.detail.is_empty() {
                s.text(
                    (right_x, y + 29, right_w, 16),
                    &row.detail,
                    sub,
                    12.5,
                    Align::Right,
                );
            }
        }

        if self.rows.len() > PLAYTIME_ROWS {
            let more = format!("{} of {}", self.cursor + 1, self.rows.len());
            label_into(
                &mut s.px,
                W,
                (
                    0,
                    PLAYTIME_ROWS_Y + PLAYTIME_ROWS as u32 * PLAYTIME_ROW_H + 1,
                    W,
                    16,
                ),
                &more,
                DIM,
                12.0,
                false,
            );
        }

        legends_into(
            &mut s.px,
            W,
            (0, H - PLAYTIME_HINTS_H, W, PLAYTIME_HINTS_H),
            &self.legends,
            INK,
        );
    }
}

fn clock(secs: u32) -> String {
    match secs >= 3600 {
        true => format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60),
        false => format!("{}:{:02}", secs / 60, secs % 60),
    }
}

/// Pictures cut down to a tile, kept so that moving through a folder does not decode them again.
fn thumb(path: &Path, w: u32, h: u32) -> Option<Arc<Vec<u8>>> {
    type Thumbs = Mutex<HashMap<(PathBuf, u32, u32), Option<Arc<Vec<u8>>>>>;
    static THUMBS: OnceLock<Thumbs> = OnceLock::new();
    let thumbs = THUMBS.get_or_init(Mutex::default);
    let key = (path.to_path_buf(), w, h);
    if let Some(t) = thumbs.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return t.clone();
    }
    let made = crate::art::decode_near(path, w, h)
        .and_then(|(src, sw, sh)| crate::art::cover_rgba(&src, sw, sh, w, h))
        .map(Arc::new);
    let mut thumbs = thumbs.lock().unwrap_or_else(|e| e.into_inner());
    // About 150 tiles; enough for a few folders of them.
    if thumbs.len() >= 160 {
        thumbs.clear();
    }
    thumbs.insert(key, made.clone());
    made
}

/// A track's cover, square, kept for the track playing.
fn cover(c: &Cover, side: u32) -> Option<Arc<Vec<u8>>> {
    type CachedCover = Option<(Cover, Option<Arc<Vec<u8>>>)>;
    static LAST: OnceLock<Mutex<CachedCover>> = OnceLock::new();
    let last = LAST.get_or_init(Mutex::default);
    let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((was, px)) = last.as_ref() {
        if was == c {
            return px.clone();
        }
    }
    let decoded = match c {
        Cover::Bytes(bytes) => crate::art::decode_bytes(bytes),
        Cover::File(path) => crate::art::decode_near(path, side, side),
    };
    let px = decoded
        .and_then(|(src, sw, sh)| crate::art::cover_rgba(&src, sw, sh, side, side))
        .map(Arc::new);
    *last = Some((c.clone(), px.clone()));
    px
}

#[derive(Copy, Clone)]
enum Align {
    Left,
    Centre,
    Right,
}

/// A picture being drawn, with what the apps draw on it.
struct Sheet {
    px: Vec<u8>,
    w: u32,
    h: u32,
    /// Words set as written, their letters not spaced out as the menus space theirs.
    tight: bool,
}

impl Sheet {
    fn new(w: u32, h: u32) -> Sheet {
        Sheet {
            px: vec![0u8; (w * h * 4) as usize],
            w,
            h,
            tight: false,
        }
    }

    /// How `s` is set at `px` on this sheet.
    fn layout(&self, font: &fontdue::Font, s: &str, px: f32) -> text::Layout {
        let mut layout = text::fit_as_written(font, s, f32::MAX, px, px);
        if self.tight {
            layout.tracking = 0.0;
        }
        layout
    }

    fn face(self) -> UndoFace {
        UndoFace {
            rgba: self.px,
            w: self.w,
            h: self.h,
        }
    }

    /// Lays `c` over the pixel at `x`, `y`, `cover` of it.
    fn blend(&mut self, x: u32, y: u32, c: [u8; 4], cover: f32) {
        if x >= self.w || y >= self.h {
            return;
        }
        let a = c[3] as f32 / 255.0 * cover.clamp(0.0, 1.0);
        if a <= 0.0 {
            return;
        }
        let at = ((y * self.w + x) * 4) as usize;
        let d = &mut self.px[at..at + 4];
        if a >= 1.0 {
            d.copy_from_slice(&[c[0], c[1], c[2], 0xff]);
            return;
        }
        let da = d[3] as f32 / 255.0;
        let out = a + da * (1.0 - a);
        for i in 0..3 {
            let mixed = (c[i] as f32 * a + d[i] as f32 * da * (1.0 - a)) / out;
            d[i] = mixed.round().clamp(0.0, 255.0) as u8;
        }
        d[3] = (out * 255.0).round() as u8;
    }

    fn fill(&mut self, (x, y, w, h): (u32, u32, u32, u32), c: [u8; 4]) {
        for py in y..(y + h).min(self.h) {
            for px in x..(x + w).min(self.w) {
                self.blend(px, py, c, 1.0);
            }
        }
    }

    /// How much of the pixel at `px`, `py` in a `w` by `h` box with corners `r` round is inside.
    fn inside(px: u32, py: u32, w: u32, h: u32, r: u32) -> f32 {
        let r = r.min(w / 2).min(h / 2) as f32;
        if r <= 0.0 {
            return 1.0;
        }
        let (fx, fy) = (px as f32 + 0.5, py as f32 + 0.5);
        let dx = fx - fx.clamp(r, w as f32 - r);
        let dy = fy - fy.clamp(r, h as f32 - r);
        (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0)
    }

    fn round(&mut self, (x, y, w, h): (u32, u32, u32, u32), r: u32, c: [u8; 4]) {
        for py in 0..h {
            for px in 0..w {
                let cover = Self::inside(px, py, w, h, r);
                self.blend(x + px, y + py, c, cover);
            }
        }
    }

    fn disc(&mut self, cx: u32, cy: u32, r: u32, c: [u8; 4]) {
        self.round(
            (cx.saturating_sub(r), cy.saturating_sub(r), 2 * r, 2 * r),
            r,
            c,
        );
    }

    fn image(&mut self, src: &[u8], w: u32, h: u32, x: u32, y: u32) {
        over(&mut self.px, self.w, src, w, h, x, y);
    }

    fn glyph(&mut self, glyph: Glyph, cx: u32, cy: u32, px: f32, ink: [u8; 4]) {
        let Some(font) = crate::icon::symbols_font() else {
            return;
        };
        let (m, cov) = font.rasterize(glyph.char(), px);
        let x0 = cx as i32 - m.width as i32 / 2;
        let y0 = cy as i32 - m.height as i32 / 2;
        for gy in 0..m.height {
            for gx in 0..m.width {
                let a = cov[gy * m.width + gx];
                let (x, y) = (x0 + gx as i32, y0 + gy as i32);
                if a > 0 && x >= 0 && y >= 0 {
                    self.blend(x as u32, y as u32, ink, a as f32 / 255.0);
                }
            }
        }
    }

    fn text_width(&self, s: &str, px: f32) -> f32 {
        let Some(font) = text::label_font() else {
            return 0.0;
        };
        let layout = self.layout(font, s, px);
        text::line_width(font, s, layout.px, layout.tracking)
    }

    /// `s` as written in the box, on one line, cut short with dots where it is too long.
    fn text(
        &mut self,
        (x, y, w, h): (u32, u32, u32, u32),
        s: &str,
        ink: [u8; 4],
        px: f32,
        align: Align,
    ) {
        let Some(font) = text::label_font() else {
            return;
        };
        if s.is_empty() || w == 0 {
            return;
        }
        let room = w as f32 - 2.0;
        let mut line = s.to_string();
        if self.text_width(&line, px) > room {
            let mut chars: Vec<char> = s.chars().collect();
            while !chars.is_empty() {
                chars.pop();
                let cut: String = chars.iter().collect::<String>().trim_end().to_string() + "...";
                if self.text_width(&cut, px) <= room {
                    line = cut;
                    break;
                }
            }
        }
        let layout = self.layout(font, &line, px);
        let set =
            (text::line_width(font, &line, layout.px, layout.tracking).ceil() as u32 + 2).min(w);
        let bx = match align {
            Align::Left => x,
            Align::Centre => x + (w - set) / 2,
            Align::Right => x + w - set,
        };
        let cov = text::coverage(set, h, &layout);
        for (i, a) in cov.into_iter().enumerate() {
            if a > 0 {
                let (px_, py) = (bx + i as u32 % set, y + i as u32 / set);
                self.blend(px_, py, ink, a as f32 / 255.0);
            }
        }
    }

    /// Paints `rect`, each pixel `colour` by where it is in it, as much as `shape`, a distance
    /// outside the shape at a point, says is inside.
    fn shape(
        &mut self,
        (x, y, w, h): Rect,
        shape: impl Fn(f32, f32) -> f32,
        colour: impl Fn(u32, u32) -> [u8; 4],
    ) {
        for py in y..(y + h).min(self.h) {
            for px in x..(x + w).min(self.w) {
                let cover = (0.5 - shape(px as f32 + 0.5, py as f32 + 0.5)).clamp(0.0, 1.0);
                if cover > 0.0 {
                    self.blend(px, py, colour(px - x, py - y), cover);
                }
            }
        }
    }

    /// A box with round corners shading from `top` to `bottom`.
    fn gradient(&mut self, rect: Rect, r: u32, top: [u8; 4], bottom: [u8; 4]) {
        let last = rect.3.max(2) - 1;
        self.shape(rect, edge_of(rect, r), |_, y| {
            mix(top, bottom, y as f32 / last as f32)
        });
    }

    /// A line `width` wide just inside the edge of a box with round corners.
    fn stroke(&mut self, rect: Rect, r: u32, width: f32, c: [u8; 4]) {
        let edge = edge_of(rect, r);
        self.shape(
            rect,
            |x, y| {
                let d = edge(x, y);
                d.max(-d - width)
            },
            |_, _| c,
        );
    }

    /// A soft shadow `blur` wide around a box with round corners.
    fn shadow(&mut self, (x, y, w, h): Rect, r: u32, blur: u32, c: [u8; 4]) {
        let edge = edge_of((x, y, w, h), r);
        let b = blur.max(1) as f32;
        let (x0, y0) = (x.saturating_sub(blur), y.saturating_sub(blur));
        for py in y0..(y + h + blur).min(self.h) {
            for px in x0..(x + w + blur).min(self.w) {
                let d = edge(px as f32 + 0.5, py as f32 + 0.5);
                let a = (1.0 - d / b).clamp(0.0, 1.0);
                if a > 0.0 {
                    self.blend(px, py, c, a * a);
                }
            }
        }
    }

    /// `s` with `shade` a pixel above or below it, `dy`, as if pressed into the surface or
    /// standing up from it.
    #[allow(clippy::too_many_arguments)]
    fn etched(
        &mut self,
        (x, y, w, h): Rect,
        s: &str,
        ink: [u8; 4],
        px: f32,
        align: Align,
        shade: [u8; 4],
        dy: i32,
    ) {
        let sy = (y as i32 + dy).max(0) as u32;
        self.text((x, sy, w, h), s, shade, px, align);
        self.text((x, y, w, h), s, ink, px, align);
    }

    /// As [`Sheet::glyph`], with `shade` a pixel above or below it.
    #[allow(clippy::too_many_arguments)]
    fn etched_glyph(
        &mut self,
        glyph: Glyph,
        cx: u32,
        cy: u32,
        px: f32,
        ink: [u8; 4],
        shade: [u8; 4],
        dy: i32,
    ) {
        self.glyph(glyph, cx, (cy as i32 + dy).max(0) as u32, px, shade);
        self.glyph(glyph, cx, cy, px, ink);
    }

    /// The part `rect` of a sheet the same size as this one, laid over it.
    fn copy_from(&mut self, src: &[u8], (x, y, w, h): Rect) {
        for py in y..(y + h).min(self.h) {
            let from = ((py * self.w + x) * 4) as usize;
            let to = ((py * self.w + (x + w).min(self.w)) * 4) as usize;
            self.px[from..to].copy_from_slice(&src[from..to]);
        }
    }

    /// `text` set in `rect`, wrapped, each line set as `align` says.
    fn wrapped_aligned(
        &mut self,
        (x, y, w, h): Rect,
        s: &str,
        ink: [u8; 4],
        px: f32,
        align: Align,
    ) {
        let Some(font) = text::label_font() else {
            return;
        };
        let line_h = (px * 1.45) as u32;
        let all = text::wrap_as_written(font, s, w as f32 - 4.0, px);
        for (i, line) in all.iter().enumerate() {
            let ly = y + i as u32 * line_h;
            if ly + line_h > y + h + line_h / 2 {
                break;
            }
            self.text((x, ly, w, line_h), line, ink, px, align);
        }
    }
}

/// How far the point `px`, `py` is outside a box with corners `r` round: less than nothing
/// inside it.
fn edge(px: f32, py: f32, (x, y, w, h): (f32, f32, f32, f32), r: f32) -> f32 {
    let r = r.min(w / 2.0).min(h / 2.0).max(0.0);
    let qx = (px - x - w / 2.0).abs() - (w / 2.0 - r);
    let qy = (py - y - h / 2.0).abs() - (h / 2.0 - r);
    qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - r
}

fn edge_of((x, y, w, h): Rect, r: u32) -> impl Fn(f32, f32) -> f32 {
    let b = (x as f32, y as f32, w as f32, h as f32);
    move |px, py| edge(px, py, b, r as f32)
}

/// `a` turning to `b` as `t` goes from nothing to one.
fn mix(a: [u8; 4], b: [u8; 4], t: f32) -> [u8; 4] {
    let t = t.clamp(0.0, 1.0);
    std::array::from_fn(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}

/// A colour from its hex, solid.
const fn rgb(hex: u32) -> [u8; 4] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 0xff]
}

/// A colour from its hex, `a` solid.
const fn rgba(hex: u32, a: u8) -> [u8; 4] {
    [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, a]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_glyph_is_in_the_symbols_font() {
        let font = crate::icon::symbols_font().unwrap();
        for g in [
            Glyph::Folder,
            Glyph::FolderOpen,
            Glyph::File,
            Glyph::Picture,
            Glyph::Video,
            Glyph::Audio,
            Glyph::Text,
            Glyph::Pdf,
            Glyph::Book,
            Glyph::Script,
            Glyph::Archive,
            Glyph::Game,
            Glyph::Play,
            Glyph::Pause,
            Glyph::Next,
            Glyph::Previous,
            Glyph::Card,
            Glyph::Copy,
            Glyph::Cut,
            Glyph::Paste,
            Glyph::Delete,
            Glyph::Rename,
            Glyph::NewFolder,
            Glyph::Album,
            Glyph::Check,
            Glyph::Chevron,
            Glyph::PlayCircle,
            Glyph::Film,
            Glyph::Pictures,
            Glyph::Music,
            Glyph::Shelf,
            Glyph::UpFolder,
            Glyph::Alert,
            Glyph::Close,
            Glyph::Globe,
        ] {
            assert_ne!(
                font.lookup_glyph_index(g.char()),
                0,
                "{g:?} is not in the font"
            );
        }
    }

    #[test]
    fn a_grid_keeps_the_cursors_row_in_view() {
        assert_eq!(first_shown(10, 9, 12, 4), 0);
        assert_eq!(first_shown(40, 0, 12, 4), 0);
        assert_eq!(first_shown(40, 21, 12, 4), 16);
        assert_eq!(first_shown(40, 39, 12, 4), 28);
        assert_eq!(first_shown(30, 29, 7, 1), 23);
    }
}
