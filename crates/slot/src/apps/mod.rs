//! Apps: the Apps shelf's carts, the built-in ones, and the Ports shelf's. Each opens on its own
//! from the shelf; a page opens over the last, and B goes up a folder or back to the one before,
//! then to the shelf.

pub mod covers;
pub mod epub;
pub mod files;
pub mod manage;
pub mod music;
pub mod ports;
pub mod reader;
pub mod video;

use std::path::{Path, PathBuf};

use slot_input::{Action, Btn};
use slot_store::{Cart, Platform};
use slot_ui::{
    AppPage, ButtonLegend, Dialog, FileRow, FilesPage, GalleryPage, Legend, LibraryPage, Menu,
    MenuRow, MusicPage, MusicTrack, ReaderPage, Tile, VideoOsd, ViewerPage, BOOKS_ACCENT,
    MANUALS_ACCENT,
};

use crate::app::PageModel;
use covers::{Covers, Look};
use files::{Browser, Entry, Kind};
use music::{Music, MusicView};
use reader::{Pages, Reader};
use video::Video;

const BOOKS: &[Kind] = &[Kind::Text, Kind::Epub, Kind::Pdf];
const MANUALS: &[Kind] = &[Kind::Pdf, Kind::Text, Kind::Epub, Kind::Picture];
const GALLERY: &[Kind] = &[Kind::Picture, Kind::Video];
/// How far L1, R1, Left and Right skip through a video, in seconds.
const VIDEO_SKIP: f64 = 10.0;
/// Whether Files lays out its folders as a grid of icons, "grid", or a list.
const FILES_VIEW: &str = "Config/files-view";

/// How a browser screen lays out its folder.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Style {
    Files,
    Gallery,
    Library { accent: [u8; 3] },
}

/// The built-in apps, as the shelf lists them: a name, the folder each opens on, its filter and
/// its style.
const BUILT_IN: [(&str, &str, Option<&[Kind]>, Style); 5] = [
    ("Files", "", None, Style::Files),
    (
        "Books",
        "Books",
        Some(BOOKS),
        Style::Library {
            accent: BOOKS_ACCENT,
        },
    ),
    (
        "Manuals",
        "Manuals",
        Some(MANUALS),
        Style::Library {
            accent: MANUALS_ACCENT,
        },
    ),
    ("Gallery", "Pictures", Some(GALLERY), Style::Gallery),
    ("Music", music::DIR, None, Style::Files),
];

pub enum Screen {
    Browser {
        browser: Browser,
        style: Style,
    },
    Picture {
        files: Vec<PathBuf>,
        at: usize,
        chrome: bool,
    },
    Reader {
        reader: Reader,
        accent: [u8; 3],
    },
    Music {
        cursor: usize,
    },
    Video(Video),
}

/// What the App is to do once an app has had a button.
#[derive(PartialEq, Eq, Debug)]
pub enum Done {
    Stay,
    /// Back out of the app, to the shelf.
    Leave,
    /// Quit slot for this port to run.
    Port(PathBuf),
    /// Open the keyboard to name a file or folder, then pass the result to [`Apps::typed`].
    Type {
        title: String,
        text: String,
    },
}

#[derive(Clone, PartialEq, Eq, Debug)]
struct Clipboard {
    path: PathBuf,
    cut: bool,
}

enum Overlay {
    Menu { cursor: usize },
    Delete(PathBuf),
    Copying(manage::Copy),
}

enum PendingType {
    Rename(PathBuf),
    NewFolder,
}

#[derive(Copy, Clone, PartialEq, Eq)]
enum FileAction {
    Copy,
    Cut,
    Paste,
    Rename,
    Delete,
    NewFolder,
}

impl FileAction {
    const ALL: [FileAction; 6] = [
        FileAction::Copy,
        FileAction::Cut,
        FileAction::Paste,
        FileAction::Rename,
        FileAction::Delete,
        FileAction::NewFolder,
    ];

    fn label(self) -> &'static str {
        match self {
            FileAction::Copy => "Copy",
            FileAction::Cut => "Cut",
            FileAction::Paste => "Paste here",
            FileAction::Rename => "Rename",
            FileAction::Delete => "Delete",
            FileAction::NewFolder => "New folder",
        }
    }
}

pub struct Apps {
    root: PathBuf,
    /// The screen the apps fill, which their lists and grids are paged to.
    size: (u32, u32),
    stack: Vec<Screen>,
    clipboard: Option<Clipboard>,
    overlay: Option<Overlay>,
    typing: Option<PendingType>,
    /// What went wrong last, said in the footer.
    note: Option<String>,
    /// Files shows its folders as a grid of icons rather than a list.
    files_grid: bool,
    covers: Covers,
}

/// Whether `stem` names one of the built-in apps rather than a port.
pub fn built_in(stem: &str) -> bool {
    BUILT_IN.iter().any(|b| b.0 == stem)
}

/// The app that walks the whole card, and runs any script on it as a port.
pub const FILES: &str = BUILT_IN[0].0;

/// The Apps shelf, the built-in apps, then the Ports shelf, the ports. A built-in app has no
/// file; each can have a label in `Labels/APPS` or `Labels/PORTS`, named as the shelf names it.
pub fn carts(root: &Path) -> Vec<Cart> {
    let cart = |platform: Platform, stem: String, rom: PathBuf| {
        let labels = root.join("Labels").join(platform.dir_name());
        Cart {
            platform,
            label: Some(labels.join(format!("{stem}.png"))).filter(|l| l.is_file()),
            stem,
            rom,
            title: String::new(),
            code: String::new(),
            shell: None,
        }
    };
    BUILT_IN
        .iter()
        .map(|b| cart(Platform::Apps, b.0.to_string(), PathBuf::new()))
        .chain(
            ports::scripts(root)
                .into_iter()
                .map(|p| cart(Platform::Ports, music::name(&p), p)),
        )
        .collect()
}

impl Apps {
    /// Opens the app `cart` is, straight from the shelf, to fill a screen `size`. A port has
    /// slot quit for it.
    pub fn open(root: &Path, cart: &Cart, music: &Option<Music>, size: (u32, u32)) -> (Apps, Done) {
        let mut apps = Apps {
            root: root.to_path_buf(),
            size,
            stack: Vec::new(),
            clipboard: None,
            overlay: None,
            typing: None,
            note: None,
            files_grid: std::fs::read_to_string(root.join(FILES_VIEW))
                .is_ok_and(|v| v.trim() == "grid"),
            covers: Covers::new(root),
        };
        if !cart.rom.as_os_str().is_empty() {
            let done = apps.port(&cart.rom);
            return (apps, done);
        }
        let Some(&(name, dir, only, style)) = BUILT_IN.iter().find(|b| b.0 == cart.stem) else {
            return (apps, Done::Leave);
        };
        let screen = match name {
            "Music" => {
                let _ = std::fs::create_dir_all(root.join(dir));
                let view = music.as_ref().map(Music::view).unwrap_or_default();
                Screen::Music {
                    cursor: view.at.unwrap_or(0),
                }
            }
            _ => Screen::Browser {
                browser: Browser::new(name, root.join(dir), only),
                style,
            },
        };
        apps.stack.push(screen);
        (apps, Done::Stay)
    }

    pub fn screen(&self) -> Option<&Screen> {
        self.stack.last()
    }

    /// Whether a video is playing, which the music gives way to.
    pub fn watching(&self) -> bool {
        self.stack.iter().any(|s| matches!(s, Screen::Video(_)))
    }

    pub fn set_volume(&self, volume: u8) {
        for screen in &self.stack {
            if let Screen::Video(v) = screen {
                v.set_volume(volume);
            }
        }
    }

    /// Finishes an active file copy, or backs out of a video once it has played to its end.
    pub fn tend(&mut self) {
        if let Some(Overlay::Copying(copy)) = &self.overlay {
            if let Some(result) = copy.ended() {
                let to = copy.to.clone();
                self.overlay = None;
                match result {
                    Ok(()) => {
                        self.note = None;
                        self.reload_browser(Some(&to));
                    }
                    Err(e) => {
                        self.note = Some(if e == "Stopped" {
                            "Copy cancelled".into()
                        } else {
                            e
                        });
                        self.reload_browser(None);
                    }
                }
            }
        }
        let Some(Screen::Video(v)) = self.stack.last_mut() else {
            return;
        };
        if !v.ended() || v.error.is_some() {
            return;
        }
        match v.frame().serial {
            0 => v.error = Some("Could not play that video".into()),
            _ => {
                self.stack.pop();
            }
        }
    }

    /// Carries out the rename or new folder the keyboard was opened for.
    pub fn typed(&mut self, text: String) {
        let Some(pending) = self.typing.take() else {
            return;
        };
        match pending {
            PendingType::Rename(path) => match manage::rename(&path, &text) {
                Ok(to) => {
                    if let Some(clip) = &mut self.clipboard {
                        if clip.path == path {
                            clip.path = to.clone();
                        }
                    }
                    self.note = None;
                    self.reload_browser(Some(&to));
                }
                Err(e) => self.note = Some(e),
            },
            PendingType::NewFolder => {
                let Some(Screen::Browser { browser, .. }) = self.stack.last() else {
                    return;
                };
                match manage::new_folder(&browser.dir, &text) {
                    Ok(to) => {
                        self.note = None;
                        self.reload_browser(Some(&to));
                    }
                    Err(e) => self.note = Some(e),
                }
            }
        }
    }

    pub fn cancel_typing(&mut self) {
        self.typing = None;
    }

    fn reload_browser(&mut self, select: Option<&Path>) {
        if let Some(Screen::Browser { browser, .. }) = self.stack.last_mut() {
            browser.reload(select);
        }
    }

    /// Refreshes the open browser if it is currently showing `Pictures` (e.g. after a screenshot).
    pub fn refresh_pictures(&mut self) {
        let pics = self.root.join(crate::screenshot::DIR);
        if let Some(Screen::Browser { browser, .. }) = self.stack.last_mut() {
            if browser.dir.starts_with(&pics) {
                browser.reload(None);
            }
        }
    }

    /// The music page's tracks: the queue playing, else all of `Music`.
    fn music_rows(&self, view: &MusicView) -> Vec<PathBuf> {
        match view.queue.is_empty() {
            true => music::tracks(&self.root.join(music::DIR)),
            false => view.queue.clone(),
        }
    }

    /// What can be done here, as the menu lists it.
    fn file_actions(&self, browser: &Browser) -> Vec<FileAction> {
        let selected = browser.selected();
        let protected = selected.is_some_and(|e| manage::kept(&self.root, &e.path));
        FileAction::ALL
            .into_iter()
            .filter(|&a| {
                file_action_can(selected.is_some(), protected, self.clipboard.is_some(), a)
            })
            .collect()
    }

    fn open_entry(
        &mut self,
        entry: Entry,
        style: Style,
        music: &mut Option<Music>,
        volume: u8,
    ) -> Done {
        let root = self.root.clone();
        let accent = match style {
            Style::Library { accent } => accent,
            _ => BOOKS_ACCENT,
        };
        let open = match entry.kind {
            Kind::Folder => {
                if let Some(Screen::Browser { browser, .. }) = self.stack.last_mut() {
                    browser.enter(entry.path);
                    self.note = None;
                }
                return Done::Stay;
            }
            Kind::Picture => {
                let Some(Screen::Browser { browser, .. }) = self.stack.last() else {
                    return Done::Stay;
                };
                let (files, at) = browser.siblings(Kind::Picture, &entry.path);
                Screen::Picture {
                    files,
                    at,
                    chrome: true,
                }
            }
            Kind::Text | Kind::Epub | Kind::Pdf => {
                match Reader::open(&root, &entry.path, self.size) {
                    Ok(reader) => Screen::Reader { reader, accent },
                    Err(e) => {
                        self.note = Some(e);
                        return Done::Stay;
                    }
                }
            }
            Kind::Audio => {
                let Some(Screen::Browser { browser, .. }) = self.stack.last() else {
                    return Done::Stay;
                };
                let (files, at) = browser.siblings(Kind::Audio, &entry.path);
                music.get_or_insert_with(Music::spawn).play(files, at);
                Screen::Music { cursor: at }
            }
            Kind::Video => Screen::Video(Video::open(&root, &entry.path, 0.0, volume)),
            Kind::Script => return self.port(&entry.path),
            Kind::Other => {
                self.note = Some(format!("Nothing here opens {}", entry.name));
                return Done::Stay;
            }
        };
        self.note = None;
        self.stack.push(open);
        Done::Stay
    }

    fn overlay_input(&mut self, btn: Btn) -> Done {
        match self.overlay.take() {
            Some(Overlay::Copying(copy)) => {
                if btn == Btn::B {
                    copy.cancel();
                }
                self.overlay = Some(Overlay::Copying(copy));
                Done::Stay
            }
            Some(Overlay::Delete(path)) => match btn {
                Btn::A => {
                    match manage::delete(&path) {
                        Ok(()) => {
                            if self.clipboard.as_ref().is_some_and(|c| c.path == path) {
                                self.clipboard = None;
                            }
                            self.note = None;
                            self.reload_browser(None);
                        }
                        Err(e) => self.note = Some(e),
                    }
                    Done::Stay
                }
                Btn::B => Done::Stay,
                _ => {
                    self.overlay = Some(Overlay::Delete(path));
                    Done::Stay
                }
            },
            Some(Overlay::Menu { mut cursor }) => {
                let actions = match self.stack.last() {
                    Some(Screen::Browser { browser, .. }) => self.file_actions(browser),
                    _ => Vec::new(),
                };
                let n = actions.len().max(1);
                match btn {
                    Btn::B | Btn::X => Done::Stay,
                    Btn::Up => {
                        cursor = (cursor + n - 1) % n;
                        self.overlay = Some(Overlay::Menu { cursor });
                        Done::Stay
                    }
                    Btn::Down => {
                        cursor = (cursor + 1) % n;
                        self.overlay = Some(Overlay::Menu { cursor });
                        Done::Stay
                    }
                    Btn::A => {
                        let Some(&action) = actions.get(cursor) else {
                            return Done::Stay;
                        };
                        let Some(Screen::Browser { browser, .. }) = self.stack.last() else {
                            return Done::Stay;
                        };
                        let (dir, selected) = (browser.dir.clone(), browser.selected().cloned());
                        match action {
                            FileAction::Copy => {
                                if let Some(entry) = selected {
                                    self.clipboard = Some(Clipboard {
                                        path: entry.path,
                                        cut: false,
                                    });
                                    self.note = None;
                                }
                                Done::Stay
                            }
                            FileAction::Cut => {
                                if let Some(entry) = selected {
                                    self.clipboard = Some(Clipboard {
                                        path: entry.path,
                                        cut: true,
                                    });
                                    self.note = None;
                                }
                                Done::Stay
                            }
                            FileAction::Paste => {
                                let Some(clip) = self.clipboard.clone() else {
                                    return Done::Stay;
                                };
                                if clip.cut {
                                    match manage::move_into(&clip.path, &dir) {
                                        Ok(to) => {
                                            self.clipboard = None;
                                            self.note = None;
                                            self.reload_browser(Some(&to));
                                        }
                                        Err(e) => self.note = Some(e),
                                    }
                                } else {
                                    match manage::Copy::start(&clip.path, &dir) {
                                        Ok(copy) => {
                                            self.note = None;
                                            self.overlay = Some(Overlay::Copying(copy));
                                        }
                                        Err(e) => self.note = Some(e),
                                    }
                                }
                                Done::Stay
                            }
                            FileAction::Rename => {
                                if let Some(entry) = selected {
                                    self.typing = Some(PendingType::Rename(entry.path));
                                    return Done::Type {
                                        title: "Rename".into(),
                                        text: entry.name,
                                    };
                                }
                                Done::Stay
                            }
                            FileAction::Delete => {
                                if let Some(entry) = selected {
                                    self.overlay = Some(Overlay::Delete(entry.path));
                                }
                                Done::Stay
                            }
                            FileAction::NewFolder => {
                                self.typing = Some(PendingType::NewFolder);
                                Done::Type {
                                    title: "New folder".into(),
                                    text: String::new(),
                                }
                            }
                        }
                    }
                    _ => {
                        self.overlay = Some(Overlay::Menu { cursor });
                        Done::Stay
                    }
                }
            }
            None => Done::Stay,
        }
    }

    pub fn input(&mut self, action: Action, music: &mut Option<Music>, volume: u8) -> Done {
        let Action::GbaDown(btn) = action else {
            return match action {
                Action::QuickMenu => Done::Leave,
                _ => Done::Stay,
            };
        };
        if self.overlay.is_some() {
            return self.overlay_input(btn);
        }
        if btn == Btn::B {
            self.note = None;
            if let Some(Screen::Browser { browser, .. }) = self.stack.last_mut() {
                if browser.up() {
                    return Done::Stay;
                }
            }
            self.stack.pop();
            return match self.stack.is_empty() {
                true => Done::Leave,
                false => Done::Stay,
            };
        }
        let root = self.root.clone();
        let view = music.as_ref().map(Music::view).unwrap_or_default();
        let music_rows = match self.stack.last() {
            Some(Screen::Music { .. }) => self.music_rows(&view),
            _ => Vec::new(),
        };
        match self.stack.last_mut() {
            Some(Screen::Browser { browser, style }) => {
                let style = *style;
                let n = browser.entries.len();
                match btn {
                    Btn::X if style == Style::Files => {
                        self.overlay = Some(Overlay::Menu { cursor: 0 });
                    }
                    Btn::Y if style == Style::Files => {
                        self.files_grid = !self.files_grid;
                        let view = if self.files_grid { "grid" } else { "list" };
                        let _ = std::fs::create_dir_all(root.join("Config"));
                        let _ = slot_store::atomic_write(&root.join(FILES_VIEW), view.as_bytes());
                    }
                    Btn::A => {
                        if let Some(entry) = browser.selected().cloned() {
                            return self.open_entry(entry, style, music, volume);
                        }
                    }
                    _ if n > 0 => {
                        let (w, h) = self.size;
                        match style {
                            Style::Files if self.files_grid => {
                                let (cols, rows) = slot_ui::files_grid(w, h);
                                grid_move(&mut browser.cursor, n, cols, cols * rows, btn);
                            }
                            Style::Files => {
                                let page = slot_ui::files_rows(h);
                                match btn {
                                    Btn::Up => browser.cursor = (browser.cursor + n - 1) % n,
                                    Btn::Down => browser.cursor = (browser.cursor + 1) % n,
                                    Btn::Left | Btn::L1 => {
                                        browser.cursor = browser.cursor.saturating_sub(page)
                                    }
                                    Btn::Right | Btn::R1 => {
                                        browser.cursor = (browser.cursor + page).min(n - 1)
                                    }
                                    _ => {}
                                }
                            }
                            Style::Gallery | Style::Library { .. } => {
                                let (cols, rows) = match style {
                                    Style::Gallery => slot_ui::gallery_grid(w, h),
                                    _ => slot_ui::library_grid(w, h),
                                };
                                grid_move(&mut browser.cursor, n, cols, cols * rows, btn);
                            }
                        }
                    }
                    _ => {}
                }
            }
            Some(Screen::Picture { files, at, chrome }) => {
                let n = files.len().max(1);
                match btn {
                    Btn::A => *chrome = !*chrome,
                    Btn::Left | Btn::L1 | Btn::Up => *at = (*at + n - 1) % n,
                    Btn::Right | Btn::R1 | Btn::Down => *at = (*at + 1) % n,
                    _ => {}
                }
            }
            Some(Screen::Reader { reader, .. }) => {
                let by = match btn {
                    Btn::Left | Btn::Up => -1,
                    Btn::Right | Btn::Down | Btn::A => 1,
                    Btn::L1 | Btn::L2 => -10,
                    Btn::R1 | Btn::R2 => 10,
                    _ => 0,
                };
                if by != 0 {
                    reader.turn(&root, by);
                }
            }
            Some(Screen::Music { cursor }) => {
                let n = music_rows.len().max(1);
                match btn {
                    Btn::Up => *cursor = (*cursor + n - 1) % n,
                    Btn::Down => *cursor = (*cursor + 1) % n,
                    Btn::A if !music_rows.is_empty() => {
                        let now = view.playing().map(Path::to_path_buf);
                        match (music.as_mut(), music_rows.get(*cursor) == now.as_ref()) {
                            (Some(m), true) => m.toggle(),
                            _ => music
                                .get_or_insert_with(Music::spawn)
                                .play(music_rows.clone(), *cursor),
                        }
                    }
                    Btn::X => {
                        if let Some(m) = music {
                            m.toggle();
                        }
                    }
                    Btn::L1 | Btn::R1 => {
                        if let Some(m) = music {
                            m.skip(if btn == Btn::L1 { -1 } else { 1 });
                        }
                    }
                    Btn::Y => {
                        if let Some(m) = music {
                            m.stop();
                        }
                    }
                    _ => {}
                }
            }
            Some(Screen::Video(v)) => {
                v.poke_osd();
                match btn {
                    Btn::A | Btn::X => v.toggle(),
                    Btn::L1 | Btn::R1 | Btn::Left | Btn::Right => {
                        let back = matches!(btn, Btn::L1 | Btn::Left);
                        let to = (v.at() + if back { -VIDEO_SKIP } else { VIDEO_SKIP }).max(0.0);
                        let path = v.path.clone();
                        let total = v.total();
                        // The old one's ffmpegs end before the new one's start.
                        self.stack.pop();
                        let next = Video::open(&root, &path, to, volume);
                        next.set_total(total);
                        self.stack.push(Screen::Video(next));
                    }
                    _ => {}
                }
            }
            None => return Done::Leave,
        }
        Done::Stay
    }

    fn port(&mut self, script: &Path) -> Done {
        match ports::queue(&self.root, script) {
            Ok(()) => Done::Port(script.to_path_buf()),
            Err(e) => {
                eprintln!("slot: ports: {e}");
                self.note = Some("Could not start that port".into());
                Done::Stay
            }
        }
    }

    pub fn page(&self, music: Option<&MusicView>) -> Option<PageModel> {
        let note = self.note.clone().unwrap_or_default();
        let back = Legend::new(ButtonLegend::B, "Back");
        // The folder a picture, book or video was opened from, which B goes back to.
        let under = match self.stack.iter().rev().nth(1) {
            Some(Screen::Browser { browser, .. }) => heading(browser).0,
            _ => String::new(),
        };
        Some(PageModel::Screen(match self.stack.last()? {
            Screen::Browser { browser, style } => match *style {
                Style::Files => AppPage::Files(self.files_page(browser, note)),
                Style::Gallery => AppPage::Gallery(self.gallery_page(browser, note)),
                Style::Library { accent } => {
                    AppPage::Library(self.library_page(browser, accent, note))
                }
            },
            Screen::Picture { files, at, chrome } => {
                let path = files.get(*at).cloned().unwrap_or_default();
                AppPage::Viewer(ViewerPage {
                    name: music::name(&path),
                    path,
                    back: under,
                    place: format!("{} of {}", at + 1, files.len()),
                    chrome: *chrome,
                    error: None,
                    legends: vec![
                        Legend::new(ButtonLegend::Left, "Previous"),
                        Legend::new(ButtonLegend::Right, "Next"),
                        Legend::new(ButtonLegend::A, "Hide"),
                    ],
                })
            }
            Screen::Reader { reader, accent } => {
                let (lines, picture, error) = match (&reader.pages, &reader.drawn) {
                    (Pages::Pdf { .. }, Ok(path)) => (Vec::new(), Some(path.clone()), None),
                    (Pages::Pdf { .. }, Err(e)) => (Vec::new(), None, Some(e.clone())),
                    (Pages::Text(_), _) => (reader.lines(), None, None),
                };
                AppPage::Reader(ReaderPage {
                    title: reader.title.clone(),
                    accent: *accent,
                    page: reader.page,
                    pages: reader.count(),
                    lines,
                    picture,
                    error,
                    legends: vec![
                        Legend::new(ButtonLegend::B, "Close"),
                        Legend::new(ButtonLegend::Right, "Turn"),
                        Legend::new(ButtonLegend::R1, "10 Pages"),
                    ],
                })
            }
            Screen::Music { cursor } => {
                let view = music.cloned().unwrap_or_default();
                let tracks = self.music_rows(&view);
                let playing = view.playing().map(Path::to_path_buf);
                let now = playing
                    .as_ref()
                    .and_then(|p| tracks.iter().position(|t| t == p));
                let loaded = playing.is_some();
                let heading = match view.queue.is_empty() {
                    true => "All music",
                    false => "Up next",
                };
                let status = match (&view.error, tracks.is_empty()) {
                    (Some(e), _) => e.clone(),
                    (None, true) => format!("Put music in {}", music::DIR),
                    (None, false) => String::new(),
                };
                let title = if view.title.is_empty() {
                    playing.as_deref().map(music::name).unwrap_or_default()
                } else {
                    view.title.clone()
                };
                AppPage::Music(MusicPage {
                    title,
                    artist: view.artist,
                    cover: view.cover,
                    secs: view.secs,
                    total: view.total,
                    loaded,
                    paused: view.paused,
                    heading: heading.into(),
                    tracks: tracks
                        .iter()
                        .map(|t| MusicTrack {
                            name: music::name(t),
                            album: music::album(&self.root, t),
                        })
                        .collect(),
                    now,
                    cursor: (*cursor).min(tracks.len().saturating_sub(1)),
                    status,
                    legends: vec![
                        Legend::new(ButtonLegend::L1, "Previous"),
                        Legend::new(ButtonLegend::R1, "Next"),
                        Legend::new(ButtonLegend::A, "Play"),
                        Legend::new(
                            ButtonLegend::X,
                            if view.paused { "Resume" } else { "Pause" },
                        ),
                        Legend::new(ButtonLegend::Y, "Stop"),
                    ],
                })
            }
            Screen::Video(v) => match &v.error {
                Some(e) => AppPage::Viewer(ViewerPage {
                    name: v.title.clone(),
                    path: v.path.clone(),
                    back: under,
                    place: String::new(),
                    chrome: true,
                    error: Some(e.clone()),
                    legends: Vec::new(),
                }),
                None => {
                    let osd = v.osd_shown().then(|| VideoOsd {
                        title: v.title.clone(),
                        secs: v.at().max(0.0) as u32,
                        total: v.total(),
                        paused: v.paused(),
                        legends: vec![
                            back,
                            Legend::new(ButtonLegend::A, if v.paused() { "Play" } else { "Pause" }),
                            Legend::new(ButtonLegend::Right, "10s"),
                        ],
                    });
                    return Some(PageModel::Video(VideoModel {
                        path: v.path.clone(),
                        frame: v.frame(),
                        osd,
                    }));
                }
            },
        }))
    }

    fn files_page(&self, browser: &Browser, note: String) -> FilesPage {
        let cut_path = self
            .clipboard
            .as_ref()
            .filter(|c| c.cut)
            .map(|c| c.path.as_path());
        let rows: Vec<FileRow> = browser
            .entries
            .iter()
            .map(|e| FileRow {
                name: e.name.clone(),
                icon: e.icon(),
                size: e.size_text(),
                date: e.date_text(),
                faded: cut_path == Some(e.path.as_path()),
                picture: (e.kind == Kind::Picture).then(|| e.path.clone()),
            })
            .collect();
        let meta = count_label(rows.len());
        let status = if !note.is_empty() {
            note
        } else if let Some(clip) = &self.clipboard {
            let what = clip.path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            format!("{}: {what}", if clip.cut { "Cut" } else { "Copied" })
        } else {
            crate::disk::free_bytes(&browser.dir)
                .map(|n| format!("{} free", files::bytes_text(n)))
                .unwrap_or_default()
        };
        let menu = match &self.overlay {
            Some(Overlay::Menu { cursor }) => {
                let title = browser
                    .selected()
                    .map(|e| e.name.clone())
                    .unwrap_or_else(|| "Folder".into());
                let rows = self
                    .file_actions(browser)
                    .into_iter()
                    .map(|a| MenuRow {
                        label: a.label().to_string(),
                        danger: a == FileAction::Delete,
                    })
                    .collect();
                Some(Menu {
                    title,
                    rows,
                    cursor: *cursor,
                })
            }
            _ => None,
        };
        let dialog = match &self.overlay {
            Some(Overlay::Delete(path)) => {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("this item");
                Some(Dialog {
                    title: "Delete".into(),
                    body: format!("Delete {name}? This cannot be undone."),
                    progress: None,
                    legends: vec![
                        Legend::new(ButtonLegend::B, "Cancel"),
                        Legend::new(ButtonLegend::A, "Delete"),
                    ],
                })
            }
            Some(Overlay::Copying(copy)) => Some(Dialog {
                title: "Copying".into(),
                body: format!(
                    "{}  ({} / {})",
                    copy.name,
                    files::bytes_text(copy.done_bytes()),
                    files::bytes_text(copy.total)
                ),
                progress: Some(copy.progress()),
                legends: vec![Legend::new(ButtonLegend::B, "Cancel")],
            }),
            _ => None,
        };
        FilesPage {
            crumbs: browser.crumbs(&browser.title),
            grid: self.files_grid,
            cursor: browser.cursor.min(rows.len().saturating_sub(1)),
            rows,
            status,
            meta,
            legends: vec![
                Legend::new(ButtonLegend::A, "Open"),
                Legend::new(ButtonLegend::X, "Actions"),
                Legend::new(
                    ButtonLegend::Y,
                    if self.files_grid { "List" } else { "Grid" },
                ),
            ],
            menu,
            dialog,
        }
    }

    fn gallery_page(&self, browser: &Browser, note: String) -> GalleryPage {
        let tiles: Vec<Tile> = browser
            .entries
            .iter()
            .map(|e| {
                let picture = match e.kind {
                    Kind::Picture => Some(e.path.clone()),
                    Kind::Folder => files::first_picture(&e.path),
                    _ => None,
                };
                Tile {
                    name: e.name.clone(),
                    icon: e.icon(),
                    picture,
                    detail: String::new(),
                    read: None,
                    lines: Vec::new(),
                }
            })
            .collect();
        let meta = count_label(tiles.len());
        let cursor = browser.cursor.min(tiles.len().saturating_sub(1));
        let status = match (note.is_empty(), tiles.len()) {
            (false, _) => note,
            (true, 0) => String::new(),
            (true, n) => format!("{} of {n}", cursor + 1),
        };
        let (title, back) = heading(browser);
        GalleryPage {
            title,
            back,
            meta,
            cursor,
            tiles,
            status,
            legends: vec![Legend::new(ButtonLegend::A, "Open")],
        }
    }

    fn library_page(&self, browser: &Browser, accent: [u8; 3], note: String) -> LibraryPage {
        let progress = reader::progress(&self.root);
        let tiles: Vec<Tile> = browser
            .entries
            .iter()
            .map(|e| {
                let read = progress.get(&e.path).copied();
                let (name, detail, picture, lines) = match e.kind {
                    Kind::Folder => (e.name.clone(), e.size_text(), None, Vec::new()),
                    Kind::Picture => (
                        music::name(&e.path),
                        "IMG".into(),
                        Some(e.path.clone()),
                        Vec::new(),
                    ),
                    _ => {
                        let fmt = match e.kind {
                            Kind::Pdf => "PDF",
                            Kind::Epub => "EPUB",
                            Kind::Text => "TXT",
                            _ => e.kind.label(),
                        };
                        let detail = match read {
                            Some(p) => format!("{fmt} · {p}%"),
                            None => fmt.into(),
                        };
                        let (picture, lines) = match self.covers.get(&e.path) {
                            Some(Look::Picture(p)) => (Some(p), Vec::new()),
                            Some(Look::Lines(l)) => (None, l),
                            _ => (None, Vec::new()),
                        };
                        (music::name(&e.path), detail, picture, lines)
                    }
                };
                Tile {
                    name,
                    icon: e.icon(),
                    picture,
                    detail,
                    read,
                    lines,
                }
            })
            .collect();
        let meta = count_label(tiles.len());
        let (title, back) = heading(browser);
        LibraryPage {
            title,
            back,
            accent,
            meta,
            cursor: browser.cursor.min(tiles.len().saturating_sub(1)),
            tiles,
            status: note,
            legends: vec![Legend::new(ButtonLegend::A, "Read")],
        }
    }
}

/// The folder `browser` is in, named as its bar names it, and the one B goes back to: none at
/// the top, where B ejects the app.
fn heading(browser: &Browser) -> (String, Option<String>) {
    let mut crumbs = browser.crumbs(&browser.title);
    let title = crumbs.pop().unwrap_or_default();
    (title, crumbs.pop())
}

fn file_action_can(has_sel: bool, protected: bool, has_clip: bool, action: FileAction) -> bool {
    match action {
        FileAction::Copy | FileAction::Cut | FileAction::Rename | FileAction::Delete => {
            has_sel && !protected
        }
        FileAction::Paste => has_clip,
        FileAction::NewFolder => true,
    }
}

fn count_label(n: usize) -> String {
    match n {
        0 => "Empty".into(),
        1 => "1 item".into(),
        n => format!("{n} items"),
    }
}

fn grid_move(cursor: &mut usize, n: usize, cols: usize, page: usize, btn: Btn) {
    match btn {
        Btn::Left => *cursor = (*cursor + n - 1) % n,
        Btn::Right => *cursor = (*cursor + 1) % n,
        Btn::Up => {
            if *cursor >= cols {
                *cursor -= cols;
            }
        }
        Btn::Down => {
            if *cursor + cols < n {
                *cursor += cols;
            } else if *cursor / cols + 1 < n.div_ceil(cols) {
                *cursor = n - 1;
            }
        }
        Btn::L1 => *cursor = cursor.saturating_sub(page),
        Btn::R1 => *cursor = (*cursor + page).min(n - 1),
        _ => {}
    }
}

/// A video's picture and optional on-screen controls, for the frontend to show as the page.
#[derive(Clone, Debug)]
pub struct VideoModel {
    pub path: PathBuf,
    pub frame: video::Frame,
    pub osd: Option<VideoOsd>,
}

impl PartialEq for VideoModel {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path && self.frame.serial == other.frame.serial && self.osd == other.osd
    }
}
