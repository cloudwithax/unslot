use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use slot_gfx::{Canvas, GameLayout, Layout, ShaderParam, Sizing, OUT_H, OUT_W};
use slot_input::{Action, Btn, MENU_DOUBLE_TAP_MS, MUTE_CHORD_MS};
use slot_power::{Battery, Charge, LedState, LidPolicy, Power};
use slot_retro::{CoreOption, LinkChannel};
use slot_store::{
    format_stamp, parse_stamp, read_esrb_map, read_kiosk_config, read_manual_esrb_map,
    read_slot_state, scan, write_kiosk_config, write_manual_esrb, write_slot_state, Appearance,
    BatteryDisplay, BezelPick, Blending, Cart, Core, Esrb, GbPalette, KioskAuth, KioskConfig,
    Platform, Recent, Scale, Shader, SlotState, StateEntry, StateRing, Stretch, WallpaperPick,
    WallpaperTint, BLUE_LIGHT_MAX, BRIGHTNESS_MAX, BRIGHTNESS_MIN, CONTRAST_MAX, DIM_MAX,
    FF_SPEEDS, RING_MAX, RUN_AHEAD_MAX, SATURATION_MAX, VOLUME_MAX,
};
use slot_ui::{
    draw_dev_tape, draw_empty_slot, draw_flipping_sticker, draw_footer, draw_ground, draw_keyboard,
    draw_keyboard_legends, draw_slot_name, draw_slot_name_above, ease, footer_ink, repeat_gap,
    shift_down, BezelArt, ButtonLegend, ClockPicker, Draw, FfState, Hud, HudKind, Icon, KeyLayout,
    Keyboard, KeyboardTex, Legend, LetterFaces, LetterPicker, LinkBadge, ListIcon, ListPage,
    ListRow, Media, Millis, Mould, PicturePage, Polaroids, PowerChoice, QrPage, QuickMenu,
    QuickMenuFaces, QuickRow, QuickValue, Refusal, Shelf, SlotChrome, Spun, TexId, TextPage, Toast,
    Typed, HINT_EDGE, LETTERS_HOLD_MS, MOUTH_H, REPEAT_DELAY_MS,
};

use crate::apps::music::Music;
use crate::apps::{Apps, Done as AppDone};
use crate::audio::Sfx;
use crate::bluetooth::{Bluetooth, BtBusy, BtView};
use crate::cable::Reject;
use crate::cast::{Cast, CastBusy, CastView};
use crate::clock::{self, Keep};
use crate::core_downloads::{CoreDownloads, CoresView};
use crate::emu::LinkPlay;
use crate::input::remap::{self, Remap, Scope};
use crate::kiosk::{self, KioskMainRow, KioskPage};
use crate::link_kind::{link_carried, link_kind, serial_option, LinkKind};
use crate::link_radio::{radio_jobs, LinkRole, RadioJob, RadioJobs};
use crate::link_screen::LinkSprites;
use crate::link_start::{link_port, LinkFail, LinkProgress, LinkStarter, LinkStep};
use crate::loading_mark::LoadingMark;
use crate::persist::{self, Snapshot};
use crate::playtime::{ActiveSession, PlaytimeStore, Sort as PlaytimeSort};
use crate::retroshelf::{Retroshelf, RetroshelfView};
use crate::romm::{Romm, RommView};
use crate::scrape::{EsrbScraper, EsrbView, ScrapeView, Scraper, SsState};
use crate::services::{Services, ServicesView, SyncProgress, Tailnet, Wanted};
use crate::side_pages::{Notes, SidePage, Step, ZonePicker};
use crate::timezone::TimeZone;
use crate::update::{Ask, Part, Stage, Track, Updates, UpdatesView};
use crate::update_server::Server;
use crate::upload::{Landed, Upload};
use crate::video_mode::{self, VideoMode};
use crate::wifi::{Busy, Network, Security, Wifi, WifiView};

pub const INSERT_S: f32 = 0.73;
/// How long an achievement's line stays up, and how long it takes to fade in and out.
const CHEEVO_MS: Millis = 4000;
/// How long a cart plays before its loading mark is let go.
const SETTLED_MS: Millis = 10_000;
const CHEEVO_FADE_MS: Millis = 250;
const INSERT_HOLD_S: f32 = 0.28;

pub const SEATED_AT: f32 = INSERT_S - INSERT_HOLD_S;

pub const EJECT_S: f32 = SEATED_AT;

/// A disc spins up once it seats and the screen goes black before its core starts, so the
/// heavier systems' cores do not load over the animation.
const SPIN_S: f32 = 0.9;
const SPIN_UP_S: f32 = 0.5;
const SPIN_RAD_S: f32 = 4.0 * std::f32::consts::PI;
const DARK_S: f32 = 0.35;

const EJECT_HOLD_S: f32 = 0.35;

pub const IN_GAME_MENU: Layout = Layout::Native;

const POWER_ON_S: f32 = 0.22;

const POWER_OFF_S: f32 = 0.16;

const FOOTER_SLIDE_S: f32 = POWER_ON_S;

pub(crate) const VOLUME_STEP: u8 = 5;

const AUTOSAVE_MS: Millis = 300_000;
const CARD_CHECK_MS: Millis = 2_000;

const BATTERY_CRITICAL: u8 = 5;

const BATTERY_POLL_MS: Millis = 10_000;
const MENU_REVEAL_MS: Millis = 180;

const CHARGE_POLL_MS: Millis = 1_000;
const HEADPHONES_POLL_MS: Millis = 500;

const BATTERY_LOW: u8 = 20;

pub const UNDO_GRACE_MS: Millis = 30_000;

pub const LINK_LOST_MS: Millis = 2000;

const PLAY_HOLD_MS: Millis = 500;
/// B held this long on the shelf hides the game, longer than a B pressed in passing.
const HIDE_HOLD_MS: Millis = 900;

const SHUTDOWN_SHOW_MS: Millis = 250;

const SLOT_NAME_IN_MS: Millis = 200;
const SLOT_NAME_HOLD_MS: Millis = 1200;
const SLOT_NAME_OUT_MS: Millis = 800;
const SLOT_NAME_ALPHA: f32 = 1.0;
const LINK_TEXT_Y: f32 = 44.0;
const LINK_LEGEND_Y: f32 = OUT_H as f32 - MOUTH_H;
pub const LINK_SCRIM: [f32; 4] = [0.0, 0.0, 0.0, 0.5];
const LINK_LEGEND_GAP: f32 = 40.0;
const LINK_LEGEND_EDGE: f32 = 0.0;

const ALERT_HOLD: f32 = 0.45;
const ALERT_GONE: f32 = 0.9;

pub enum PendingUndo {
    Save {
        stamp: String,
        evicted: Option<(String, Vec<u8>, Vec<u8>)>,
    },
    Load {
        prior: Vec<u8>,
    },
}

struct LinkSession {
    client_id: u16,
    lost_at: Option<Millis>,
}

struct LinkStarting {
    starter: LinkStarter,
    client_id: u16,
}

struct Reload {
    stem: String,
    role: LinkRow,
    cancelled: bool,
    from: LinkKind,
    from_serial: &'static str,
}

enum LinkReload {
    /// Asked for with the serial to load, and not yet taken up by the session.
    Asked(Reload, &'static str),
    Loading(Reload),
    /// The load failed, so the old serial is asked for, and not yet taken up.
    Back(Reload),
    Returning(Reload),
}

impl LinkReload {
    fn job(&mut self) -> &mut Reload {
        match self {
            LinkReload::Asked(r, _)
            | LinkReload::Loading(r)
            | LinkReload::Back(r)
            | LinkReload::Returning(r) => r,
        }
    }

    /// The job, and whether it was on its way back to the old serial.
    fn into_job(self) -> (Reload, bool) {
        match self {
            LinkReload::Asked(r, _) | LinkReload::Loading(r) => (r, false),
            LinkReload::Back(r) | LinkReload::Returning(r) => (r, true),
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum GameMenu {
    Pick(LinkRow),
    Working {
        role: LinkRow,
        step: LinkStep,
        since: Millis,
    },
    Linked {
        role: LinkRow,
        worked: Millis,
        since: Millis,
        opened: bool,
    },
    Failed {
        role: LinkRow,
        fail: LinkFail,
        worked: Millis,
        since: Millis,
    },
    Unplug {
        role: LinkRow,
        since: Millis,
    },
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LinkRow {
    Host,
    Join,
}

impl LinkRow {
    pub const ALL: [LinkRow; 2] = [LinkRow::Host, LinkRow::Join];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn text(self) -> &'static str {
        match self {
            LinkRow::Host => "Host",
            LinkRow::Join => "Join",
        }
    }

    pub fn role(self) -> LinkRole {
        match self {
            LinkRow::Host => LinkRole::Host,
            LinkRow::Join => LinkRole::Join,
        }
    }

    pub fn client_id(self) -> u16 {
        match self {
            LinkRow::Host => 0,
            LinkRow::Join => 1,
        }
    }

    pub fn other(self) -> LinkRow {
        match self {
            LinkRow::Host => LinkRow::Join,
            LinkRow::Join => LinkRow::Host,
        }
    }

    pub fn from_client_id(id: u16) -> LinkRow {
        if id == 0 {
            LinkRow::Host
        } else {
            LinkRow::Join
        }
    }
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum LinkLegend {
    Cancel,
    Mode,
    Swap,
    Link,
    Ok,
    Back,
    EndLink,
}

impl LinkLegend {
    pub const ALL: [LinkLegend; 7] = [
        LinkLegend::Cancel,
        LinkLegend::Mode,
        LinkLegend::Swap,
        LinkLegend::Link,
        LinkLegend::Ok,
        LinkLegend::Back,
        LinkLegend::EndLink,
    ];

    pub fn index(self) -> usize {
        self as usize
    }
}

pub const LINKED_HOLD_MS: Millis = 1000;

pub const UNPLUG_HOLD_MS: Millis = 420;
/// What the Game Art page says on the first press of Clear All Art, before the second clears.
const CLEAR_ASK: &str = "Press A again to take every label off the card";

/// The Controls page: the scopes it can show, the one shown and its map.
struct Controls {
    scopes: Vec<Scope>,
    scope: usize,
    cursor: usize,
    remap: Remap,
    /// Whether the scope has a map of its own, or shows a wider one's.
    own: bool,
}

/// Adjustable `#pragma parameter` list for a platform's active custom shader.
struct ShaderParamsModal {
    platform: Platform,
    shader: String,
    params: Vec<ShaderParam>,
    values: Vec<f32>,
    cursor: usize,
}

type ShaderParamCache = Mutex<HashMap<String, (Option<std::time::SystemTime>, Vec<ShaderParam>)>>;

impl Controls {
    /// The scope, a row for each of the game's buttons, and Reset.
    const ROWS: usize = remap::BUTTONS.len() + 2;

    fn scope(&self) -> &Scope {
        &self.scopes[self.scope]
    }

    fn load(&mut self, root: &Path) {
        self.own = remap::read(root, self.scope()).is_some();
        self.remap = remap::resolve(root, self.scope());
    }
}

#[derive(Debug)]
pub enum Phase {
    SetClock {
        picker: ClockPicker,
        seed: i64,
        from_menu: bool,
    },
    Shelf,
    QuickMenu {
        row: QuickRow,
    },
    Inserting {
        cart: String,
        t: f32,
        core_ready: bool,
        resumed: bool,
        clean: bool,
    },
    Playing {
        cart: String,
    },
    Ejecting {
        cart: String,
        t: f32,
    },
    /// A built-in app's cart going in, before its screen comes on.
    AppInserting {
        cart: String,
        t: f32,
    },
    /// A built-in app's screen gone off, and its cart coming back out.
    AppEjecting {
        cart: String,
        t: f32,
    },
    Polaroids {
        cart: String,
    },
    About,
    Doze {
        cart: Option<String>,
    },
    /// The Wi-Fi networks in range. `note` says why the last pick went nowhere.
    Networks {
        cursor: usize,
        note: Option<String>,
    },
    /// The Bluetooth devices paired or nearby.
    Devices {
        cursor: usize,
    },
    /// The TVs on the network to cast the screen to.
    Casting {
        cursor: usize,
    },
    /// SSH, file sharing, Syncthing, Tailscale and the VPN. `note` says why the last change went
    /// nowhere.
    Services {
        cursor: usize,
        note: Option<String>,
    },
    /// The code to scan to sign the device in to Tailscale.
    TailscaleLogin,
    /// Syncthing's device ID, as a code for its phone app to scan.
    SyncthingId,
    /// The code a phone scans to send a game, a bezel or a wallpaper. `note` says what came in last.
    Upload {
        note: Option<String>,
    },
    /// The built-in apps and the ports, as `App::apps` has them.
    Apps,
    /// unslot's and BaseOS's releases, and whether this device is behind them.
    Updates {
        cursor: usize,
    },
    /// The cores that do not come with unslot, to download, update or remove.
    CoreDownloads {
        cursor: usize,
    },
    /// Finding labels online, for all the card's systems or one. `note` says why A did nothing.
    GameArt {
        cursor: usize,
        note: Option<String>,
    },
    /// The cores that run the game on the shelf, for a system other than the GBA, whose cores
    /// are picked on its board instead.
    Cores {
        cursor: usize,
    },
    /// Which BIOS files the card has for the systems whose games are on it.
    Bios {
        cursor: usize,
    },
    /// The games a search found, from X on the shelf.
    Search {
        cursor: usize,
    },
    /// What is known of the game on the shelf, from B there, a page at a time.
    Info {
        page: usize,
    },
    /// Kiosk settings and manual ESRB editor.
    Kiosk {
        page: KioskPage,
    },
    /// RetroAchievements 3D Trophy Room and Game Set selector.
    Trophies(crate::trophies::TrophyState),
    /// RomM: its settings, the code to sign in with, and the library's systems and games.
    Romm {
        page: RommPage,
        note: Option<String>,
    },
    /// Local playtime breakdown across all played games.
    Playtime {
        cursor: usize,
        sort: PlaytimeSort,
    },
    /// RetroShelf account link and play-session sync.
    Retroshelf {
        page: RetroshelfPage,
        note: Option<String>,
    },
    /// Visual Stick LED Color Picker and Custom Cycle Sequence Editor.
    StickLed(StickLedEdit),
    /// Typing for the network or services page, which it goes back to at `cursor`.
    Keyboard {
        keys: Keyboard,
        typing: Typing,
        cursor: usize,
    },
}

/// Which picture stands behind the shelf, for the letters' glass to blur.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Ground {
    Default,
    Blur,
    Own,
}

/// A page of RomM's.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum RommPage {
    /// The server, the account, where art comes from, and the library.
    Main { cursor: usize },
    /// The code a phone scans to approve the sign in.
    SignIn,
    /// The library's systems.
    Library { cursor: usize },
    /// One system's games, as `shelf` in the list of systems.
    Games { shelf: usize, cursor: usize },
}

/// A page of RetroShelf's.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum RetroshelfPage {
    /// Account link, manual sync, and shortcut to Playtime.
    Main { cursor: usize },
    /// The QR code and user code to approve at `retroshelf.org/link`.
    SignIn,
}

/// State of the visual Stick LED Color Picker or Custom Cycle Sequence Editor.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum StickLedEdit {
    ColorPicker {
        hue: u16,
        sat: u8,
        val: u8,
        cursor: usize,
        /// `None` = editing `state.stick_led_color`; `Some(i)` = editing stop `i` of `stick_led_sequence`.
        stop: Option<usize>,
        original: [u8; 3],
    },
    Sequence {
        cursor: usize,
    },
}

/// What the keyboard is being typed for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Typing {
    Hostname,
    Password(String),
    /// The name of a network that does not announce itself.
    HiddenName,
    HiddenPassword(String),
    /// Root's password, for SSH, file sharing and Syncthing, the row `then` turned on after.
    RootPassword {
        then: Option<ServiceRow>,
    },
    /// The player's ScreenScraper username, then their password.
    SsUser,
    SsPassword(String),
    /// The player's RetroAchievements username, then their password.
    RaUser,
    RaPassword(String),
    /// A game's name to look for, from the shelf or, `again`, from the last search's results.
    Search {
        again: bool,
    },
    /// The RomM server's address.
    RommServer,
    /// PIN or password prompt to unlock Kiosk Mode.
    KioskUnlock,
    /// Setting Kiosk PIN or password; `activate` immediately locks when confirmed.
    KioskSetSecret {
        activate: bool,
    },
    /// Naming a file or folder in the file manager.
    AppName,
    /// Entering a GitHub URL or `owner/repo` to add an external libretro core.
    CustomCoreRepo,
    /// A repository to take unslot's updates from.
    UpdateServer,
}

/// A row on the services page.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum ServiceRow {
    Ssh,
    Sharing,
    Syncthing,
    Tailscale,
    Vpn,
    Password,
}

impl ServiceRow {
    const ALL: [ServiceRow; 6] = [
        ServiceRow::Ssh,
        ServiceRow::Sharing,
        ServiceRow::Syncthing,
        ServiceRow::Tailscale,
        ServiceRow::Vpn,
        ServiceRow::Password,
    ];
}

/// A page slot draws whole, for the frontend to turn into a picture when it changes.
#[derive(Clone, PartialEq, Debug)]
pub enum PageModel {
    List(ListPage),
    Qr(QrPage),
    Text(TextPage),
    Picture(PicturePage),
    Video(crate::apps::VideoModel),
    App(slot_ui::AppPage),
    /// A built-in app's screen, filling the canvas.
    Screen(slot_ui::AppPage),
}

/// The random wallpaper, once one has been looked for.
enum RandomDraw {
    Unseen,
    Bare,
    Pick(String),
}

/// A row on the network page.
enum NetRow {
    Network(Network),
    Other,
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Rack {
    Recents,
    Favorites,
    Of(Platform),
}

impl Rack {
    fn platform(self) -> Option<Platform> {
        match self {
            Rack::Of(p) => Some(p),
            Rack::Recents | Rack::Favorites => None,
        }
    }

    fn key(self) -> String {
        match self {
            Rack::Recents => "recents".into(),
            Rack::Favorites => "favorites".into(),
            Rack::Of(p) => p.dir_name().to_ascii_lowercase(),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Rack::Recents => "Recents",
            Rack::Favorites => "Favorites",
            Rack::Of(p) => p.name(),
        }
    }
}

const RECENTS_AT: usize = 0;
const FAVORITES_AT: usize = 1;

/// Where the shelf's slot name is: waiting on its face, shown since a time, or done.
#[derive(Copy, Clone)]
enum SlotName {
    Idle,
    Waiting,
    Named(Millis),
}

/// Whether a game's hardcore achievements stand, or were just given up for its tracker to hear.
#[derive(Copy, Clone, PartialEq)]
enum HardcoreGame {
    Off,
    On,
    Dropped,
}

/// The card's games being looked through again: not at all, on a thread, or on one with another
/// look queued behind it.
enum Rescan {
    Idle,
    Running(std::sync::mpsc::Receiver<Vec<Cart>>),
    Queued(std::sync::mpsc::Receiver<Vec<Cart>>),
}

pub struct App {
    phase: Phase,
    /// Set while a cart loads, so a cart that takes slot down is not seated again at boot.
    loading: Option<LoadingMark>,
    marked: bool,
    playing_since: Option<Millis>,
    /// Whether this handheld has a left stick to steer the d-pad with.
    left_stick: bool,
    reactive_led: ReactiveLed,
    custom_cycle_sent: Option<[u8; 3]>,
    custom_cycle_ms: Millis,
    shelves: Vec<(Rack, Shelf)>,
    shelf_at: usize,
    orphaned: Vec<TexId>,
    play_held: Option<Millis>,
    held_dir: Option<(Btn, Millis, usize)>,
    /// The direction held along the shelf and since when: held long enough, it opens the letters.
    letters_hold: Option<(Btn, Millis)>,
    letters: Option<LetterPicker>,
    letter_faces: Option<LetterFaces>,
    letter_frost: Option<TexId>,
    refusal: Option<Refusal>,
    refused_from: Option<f32>,
    /// The game that would not start and why, shown over the shelf until a button is pressed.
    launch_error: Option<(String, String)>,
    alert_face: Option<TexId>,
    shutdown_faces: Vec<(TexId, u32, u32)>,
    /// The disc and the cut-open shell of the highlighted cart, by its stem, for a medium whose
    /// disc turns inside a still shell.
    spin_faces: Option<(String, TexId, TexId)>,
    game_menu: Option<GameMenu>,
    link_sprites: Option<LinkSprites>,
    link_shot: Option<TexId>,
    link_hardware: LinkKind,
    last_role: LinkRow,
    link_choices: HashMap<String, LinkKind>,
    link_loaded: Option<&'static str>,
    reload: Option<LinkReload>,
    link_menu_faces: Vec<(TexId, u32, u32)>,
    link_linked_face: Option<(TexId, u32, u32)>,
    link_step_faces: Vec<(TexId, u32, u32)>,
    link_fail_faces: Vec<(TexId, u32, u32)>,
    link_legend_faces: Vec<(TexId, u32)>,
    starting: Option<LinkStarting>,
    link_transport: Option<(u16, Box<dyn LinkChannel>)>,
    /// How slot is going down, and when it may go, once the screen has shown it.
    shutdown: Option<(PowerChoice, Millis)>,
    /// Whether the picture is on a TV through HDMI rather than on the panel.
    external_display: bool,
    root: Option<PathBuf>,
    state: SlotState,
    vol_before: Vec<(u8, bool, Millis)>,
    snapshot: Option<Box<dyn Snapshot>>,
    core: Core,
    colour_pending: Option<bool>,
    palette_live: bool,
    palette_pending: Option<GbPalette>,
    /// The running game's discs and which is in the drive.
    disks: (u32, u32),
    disc_pending: Option<u32>,
    link_player: Option<u8>,
    platform: Platform,
    named_core: bool,
    video_mode: VideoMode,
    link: Option<LinkSession>,
    sfx: Option<Sfx>,
    buzz: Option<Buzz>,
    polaroids: Option<Polaroids>,
    pending: Option<(PendingUndo, Millis)>,
    legend_faces: Vec<TexId>,
    undo_face: Option<TexId>,
    clock_faces: Option<(TexId, TexId)>,
    clock_back: Option<(TexId, u32)>,
    quick_menu_faces: Option<QuickMenuFaces>,
    quick_clock_faces: Option<[(TexId, u32, u32); 2]>,
    quick_wallpaper_faces: Option<[(TexId, u32, u32); 2]>,
    quick_theme_faces: Option<[(TexId, u32, u32); 2]>,
    quick_boot_logo_faces: Option<[(TexId, u32, u32); 2]>,
    quick_hostname_faces: Option<[(TexId, u32, u32); 2]>,
    hostname: String,
    logo_job: Option<std::sync::mpsc::Receiver<(String, Result<(), String>)>>,
    logo_queue: VecDeque<String>,
    logo_cursor: Option<String>,
    /// Whether the slot of your own that is shown is pale, once its picture has been looked at.
    own_slot_light: Option<bool>,
    quick_palette_faces: Option<[(TexId, u32, u32); 2]>,
    quick_bezel_faces: [Option<[(TexId, u32, u32); 2]>; Platform::COUNT],
    /// Each platform's shader file name, while it has one.
    quick_shader_faces: [Option<[(TexId, u32, u32); 2]>; Platform::COUNT],
    game_bezel: Option<TexId>,
    /// Whether the picked bezel is a whole-screen overlay the compositor holds.
    game_overlay: bool,
    in_game_menu: Option<QuickRow>,
    /// The running core's own settings and the one picked, while Select+X has them over the game.
    core_options: Option<(Vec<CoreOption>, usize)>,
    core_options_wanted: bool,
    core_option_pending: Option<(String, String)>,
    /// The cursor on the TVs to cast to, while that page is over the game.
    game_cast: Option<usize>,
    /// The game's cheats and the cursor on them, while their page is over the game.
    cheats: Vec<crate::cheats::Cheat>,
    cheats_page: Option<usize>,
    cheats_pending: bool,
    /// The Save Backups page, while it is over the game.
    save_backups: Option<crate::save_backups::Picker>,
    /// Whether the game being played has save backups to go back to, found as its menu opens.
    has_save_backups: bool,
    /// Set once a backup is put in as the save: the session starts the game again to read it.
    restart_core: bool,
    /// The Controls page, from the Gameplay page or over a game.
    controls: Option<Controls>,
    /// The Shader Parameters page, from a system's Screen page or in-game Play Screen.
    shader_params: Option<ShaderParamsModal>,
    shader_params_cache: ShaderParamCache,
    shader_params_rev: u64,
    /// The time zone, where the device can be set to one. None keeps the clock as the player set it.
    zone: Option<TimeZone>,
    /// The time zone to pick or a release's notes to read, over the page it was opened from.
    side: Option<SidePage>,
    /// The map for the game in the slot and the game it is for, until a map changes.
    remap: Option<(Option<Scope>, Remap)>,
    /// 0 while the pause footer is off the bottom, 1 when it sits in the carousel's place.
    footer: f32,
    footer_row: Option<QuickRow>,
    states_from_menu: bool,
    menu_tap: Option<(Millis, Option<QuickRow>)>,
    sticker_face: Option<TexId>,
    /// The tape across the footer of a development build.
    dev_tape: Option<TexId>,
    about_face: Option<TexId>,
    about_back: bool,
    about_flip: f32,
    ground: Option<TexId>,
    blur: Option<TexId>,
    wallpaper: Option<TexId>,
    random_wallpaper: RandomDraw,
    battery_percent: slot_ui::Printed,
    bolt: Option<TexId>,
    hud_bolt: Option<TexId>,
    /// The footer's Wi-Fi and Bluetooth icons.
    net_faces: Option<[TexId; 3]>,
    slot_faces: Option<(TexId, TexId)>,
    shelf_platform: slot_ui::Printed,
    shelf_title: slot_ui::Printed,
    shelf_note: slot_ui::Printed,
    slot_name: SlotName,
    slot_letter: Option<char>,
    shelf_clock: slot_ui::Printed,
    hud: Hud,
    screen: f32,
    /// The game opens out of black, after a disc's launch went dark.
    launched_dark: bool,
    lift: f32,
    eject_overlay: f32,
    panel: (u32, u32),
    game_ready: bool,
    clock: f64,
    /// The card's memory of the time, so a flat battery does not take the clock with it.
    clock_keep: Keep,
    power: Option<Power>,
    idle: crate::idle::IdleTimer,
    dozed_at: Millis,
    /// Whether this doze has started a search for missing art, for Art While Asleep.
    art_asleep: bool,
    /// Whether the game in the slot was started with hardcore achievements, or hardcore was turned
    /// off during it, for its tracker to hear.
    hardcore_game: HardcoreGame,
    woke_on_press: bool,
    /// Ignore stray power key taps right after waking from hardware S3 suspend.
    suppress_power_until: Millis,
    autosave_at: Millis,
    pending_save: Option<std::thread::JoinHandle<()>>,
    card_writes: Arc<crate::card_log::CardWrites>,
    card_read_only: bool,
    card_check_at: Millis,
    battery_at: Millis,
    charge_at: Millis,
    headphones: bool,
    headphones_at: Millis,
    battery: Option<Battery>,
    last_led: Option<LedState>,
    radio: Box<dyn RadioJobs>,
    state_writer: crate::state_writer::StateWriter,
    wifi: Option<Wifi>,
    wifi_view: WifiView,
    bluetooth: Option<Bluetooth>,
    bt_view: BtView,
    cast: Option<Cast>,
    cast_view: CastView,
    services: Option<Services>,
    services_view: ServicesView,
    updates: Option<Updates>,
    /// Whether this start has looked online for updates, once the Wi-Fi was up.
    online_checked: bool,
    /// Whether the Wi-Fi was up at the last look, to send RetroAchievements' queue each time it
    /// comes up.
    cheevos_online: bool,
    cheevos_sync_at: Millis,
    /// Whether the cores are to be updated once their list is read, for Auto-Update Cores.
    cores_auto: bool,
    /// Whether a newer BaseOS that this start's check finds is fetched without asking, to go in
    /// when the device next starts.
    baseos_auto: bool,
    /// Whether the player has seen the Updates page since a new version turned up.
    update_seen: bool,
    /// The page a phone sends files to, while the Upload page is open.
    upload: Option<Upload>,
    /// The apps open, while the Apps page is.
    apps: Option<Apps>,
    /// The music player, once something has played; it plays on with the Apps page closed.
    music: Option<Music>,
    updates_view: UpdatesView,
    core_downloads: Option<CoreDownloads>,
    cores_view: CoresView,
    scraper: Option<Scraper>,
    scrape_view: ScrapeView,
    romm: Option<Romm>,
    romm_view: RommView,
    romm_conf: crate::romm::Conf,
    /// The games of the RomM system open on its page that are on the card, by id.
    romm_on_card: std::collections::HashSet<u64>,
    /// Whether the saves are to be synced with RomM once nothing is being played.
    romm_sync_due: bool,
    romm_wifi_was_up: bool,
    playtime: PlaytimeStore,
    active_play: Option<ActiveSession>,
    retroshelf: Option<Retroshelf>,
    retroshelf_view: RetroshelfView,
    retroshelf_conf: crate::retroshelf::Conf,
    /// Whether pending play sessions should be pushed to RetroShelf once idle and online.
    retroshelf_sync_due: bool,
    all_carts: Vec<Cart>,
    kiosk: KioskConfig,
    esrb: HashMap<(Platform, String), Esrb>,
    esrb_manual: HashMap<(Platform, String), Esrb>,
    esrb_scraper: Option<EsrbScraper>,
    esrb_view: EsrbView,
    /// The last search: what was typed, and the games it found by system and file name.
    search: Option<Search>,
    /// The games listed in `Config/hidden.txt`, and which of the card's games they are.
    hidden: slot_store::HiddenGames,
    hidden_keys: std::collections::HashSet<(Platform, String)>,
    /// When B went down on the shelf: held long enough, it hides the game.
    hide_held: Option<Millis>,
    random: crate::random_game::RandomGame,
    random_last: Option<(Platform, String)>,
    /// Each found game's picture for the results page, made as its row comes into view.
    search_icons: HashMap<(Platform, String), ListIcon>,
    /// How many of the scraper's new labels the shelves already show.
    labelled: usize,
    /// Carts given a label since their face was built, by shelf and index, for the face workers
    /// to build again. The old face stays up until the new one is in.
    relabelled: Vec<(usize, usize)>,
    /// Whether Game Art can ask ScreenScraper, read at boot and after a sign in.
    ss_state: SsState,
    page_face: Option<(TexId, u32, u32)>,
    /// The built-in app in the slot, and how far its screen is on.
    app_cart: String,
    app_power: f32,
    keyboard_tex: Option<KeyboardTex>,
    trophy_textures: Option<slot_ui::TrophyTextures>,
    /// The trophy room's carousel of the scope's games, which the face builder fills.
    trophy_shelf: slot_ui::Shelf,
    /// How many files Syncthing had in step when the card's games were last looked through.
    synced_seen: u64,
    /// A look through the card's games under way, whether another is wanted when it is done,
    /// and what one found, waiting for the shelf to be showing.
    rescan: Rescan,
    rescanned: Option<Vec<Cart>>,
    /// The line saying how far Syncthing has got.
    sync_face: Option<(TexId, u32, u32)>,
    /// Lines from the game's achievements waiting to be shown, the first since `cheevo_since`.
    cheevo_lines: VecDeque<String>,
    cheevo_since: Millis,
    cheevo_face: Option<(TexId, u32, u32)>,
    /// The FPS counter's line, when it is on and a core is running, and its picture.
    fps_text: Option<String>,
    fps_face: Option<(TexId, u32, u32)>,
    /// What the BIOS page lists, looked up each time it is opened.
    bios_report: Vec<crate::bios::Entry>,
    /// A RetroAchievements sign in waiting on the network.
    ra_sign_in: Option<std::sync::mpsc::Receiver<Result<crate::cheevos::Account, String>>>,
    /// A global screenshot was requested (`Menu + R1`) and awaits GL readback on the next render.
    screenshot_due: bool,
    /// Onboard Cart Studio session (cutting mat, shell/finish/shape/label/ScreenScraper toggle).
    studio: Option<crate::studio::Studio>,
    studio_art: crate::scrape::StudioArt,
    studio_fetch_rx: Option<std::sync::mpsc::Receiver<Result<crate::scrape::StudioArt, String>>>,
    studio_gen: u64,
    studio_session: u64,
    studio_face: Option<(TexId, u32, u32)>,
    studio_under: Option<[(TexId, u32, u32); 2]>,
    studio_chips: Option<(TexId, u32, u32, u32)>,
    studio_texts: HashMap<(String, crate::studio_view::Style), (TexId, u32, u32)>,
    studio_legends: HashMap<crate::studio::Legend, (TexId, u32, u32)>,
    /// Cart Studio Browser (entered from Settings -> Cart Studio): system picker,
    /// Carousel / List / Grid views, and search.
    studio_browser: Option<crate::studio_browser::StudioBrowser>,
    browser_faces: HashMap<(Platform, String), (TexId, u32, u32, u64)>,
    browser_tick: u64,
    browser_texts: HashMap<(String, crate::studio_view::Style), (TexId, u32, u32, u64)>,
    browser_legends: HashMap<crate::studio_browser::BrowserLegend, (TexId, u32, u32)>,
    browser_invalidated: Vec<(Platform, String)>,
    /// Background GitHub custom core inspection & install task from Settings -> Cores.
    custom_core_rx: Option<std::sync::mpsc::Receiver<Result<slot_store::CustomCore, String>>>,
    custom_core_note: Option<String>,
}

/// What a search was for and what it found.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Search {
    pub query: String,
    pub found: Vec<(Platform, String)>,
}

/// A nudge of the rumble motor for something done in the menus: on at `at`, for `ms`.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Buzz {
    pub at: Millis,
    pub ms: Millis,
}

/// How long the motor runs for a setting changed, and for something refused. A shorter pulse
/// does not get the motor turning.
const BUZZ_TOGGLE_MS: Millis = 60;
const BUZZ_REFUSE_MS: Millis = 150;
/// For the cart going home and coming out.
const BUZZ_SEAT_MS: Millis = 90;
const BUZZ_EJECT_MS: Millis = 70;

/// Where the player is, as the menu sounds hear it: how deep in the menus, which shelf, and
/// what the cursor is on.
#[derive(PartialEq, Eq, Debug)]
struct Feel {
    depth: usize,
    shelf: usize,
    spot: String,
}

const FACE_AHEAD: i32 = 8;
const FACE_KEEP: i32 = 12;

/// The face builder's name for the trophy room's carousel, which is not one of `shelves`.
pub const TROPHY_SHELF: usize = usize::MAX;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FaceWant {
    pub shelf: usize,
    pub index: usize,
    pub on_screen: bool,
}

fn shelves_of(carts: Vec<Cart>) -> Vec<(Rack, Shelf)> {
    let mut rows: Vec<(Rack, Vec<Cart>)> = [Rack::Recents, Rack::Favorites]
        .into_iter()
        .chain(Platform::ALL.iter().map(|p| Rack::Of(*p)))
        .map(|r| (r, Vec::new()))
        .collect();
    for cart in carts {
        if let Some((_, row)) = rows.iter_mut().find(|(r, _)| *r == Rack::Of(cart.platform)) {
            row.push(cart);
        }
    }
    rows.into_iter()
        .map(|(rack, carts)| (rack, Shelf::new(carts)))
        .collect()
}

/// "Syncing 42% · 1.2 GB left · 35 min".
pub fn sync_line(p: SyncProgress) -> String {
    let done = p.total.saturating_sub(p.need);
    let percent = (done * 100).checked_div(p.total).unwrap_or(0).min(99);
    let left = match p.need {
        n if n >= 1 << 30 => format!("{:.1} GB", n as f64 / (1u64 << 30) as f64),
        n => format!("{} MB", n.div_ceil(1 << 20)),
    };
    let mut line = format!("Syncing {percent}% \u{b7} {left} left");
    match p.secs_left {
        Some(s) if s < 60 => line.push_str(" \u{b7} under a minute"),
        Some(s) if s < 90 * 60 => line.push_str(&format!(" \u{b7} {} min", s.div_ceil(60))),
        Some(s) => line.push_str(&format!(" \u{b7} {} h {} min", s / 3600, s % 3600 / 60)),
        None => {}
    }
    line
}

impl App {
    pub fn new(carts: Vec<Cart>) -> Self {
        let all_carts = carts.clone();
        let shelves = shelves_of(carts);
        // The apps are no game to come up on.
        let shelf_at = shelves
            .iter()
            .position(|(r, s)| !s.carts.is_empty() && *r != Rack::Of(Platform::Apps))
            .unwrap_or(0);
        let state_writer = crate::state_writer::StateWriter::spawn();
        let card_writes = state_writer.card_writes();
        App {
            radio: radio_jobs(),
            state_writer,
            phase: Phase::Shelf,
            shelves,
            shelf_at,
            orphaned: Vec::new(),
            play_held: None,
            held_dir: None,
            letters_hold: None,
            letters: None,
            letter_faces: None,
            letter_frost: None,
            refusal: None,
            refused_from: None,
            launch_error: None,
            alert_face: None,
            shutdown_faces: Vec::new(),
            spin_faces: None,
            game_menu: None,
            link_sprites: None,
            link_shot: None,
            link_hardware: LinkKind::Cable,
            last_role: LinkRow::Host,
            link_choices: HashMap::new(),
            link_loaded: None,
            reload: None,
            link_menu_faces: Vec::new(),
            link_linked_face: None,
            link_step_faces: Vec::new(),
            link_fail_faces: Vec::new(),
            link_legend_faces: Vec::new(),
            starting: None,
            link_transport: None,
            shutdown: None,
            external_display: false,
            root: None,
            state: SlotState::default(),
            vol_before: Vec::new(),
            snapshot: None,
            core: Core::default(),
            colour_pending: None,
            palette_live: false,
            palette_pending: None,
            disks: (0, 0),
            disc_pending: None,
            link_player: None,
            platform: Platform::default(),
            named_core: false,
            video_mode: VideoMode::default(),
            idle: crate::idle::IdleTimer::default(),
            link: None,
            sfx: None,
            buzz: None,
            polaroids: None,
            pending: None,
            legend_faces: Vec::new(),
            undo_face: None,
            clock_faces: None,
            clock_back: None,
            quick_menu_faces: None,
            quick_clock_faces: None,
            quick_wallpaper_faces: None,
            quick_theme_faces: None,
            quick_boot_logo_faces: None,
            quick_hostname_faces: None,
            hostname: crate::services::hostname(),
            logo_job: None,
            logo_queue: VecDeque::new(),
            logo_cursor: None,
            own_slot_light: None,
            quick_palette_faces: None,
            quick_bezel_faces: [None; Platform::COUNT],
            quick_shader_faces: [None; Platform::COUNT],
            game_bezel: None,
            game_overlay: false,
            in_game_menu: None,
            core_options: None,
            core_options_wanted: false,
            core_option_pending: None,
            game_cast: None,
            cheats: Vec::new(),
            cheats_page: None,
            cheats_pending: false,
            save_backups: None,
            has_save_backups: false,
            restart_core: false,
            controls: None,
            shader_params: None,
            shader_params_cache: Mutex::new(HashMap::new()),
            shader_params_rev: 0,
            zone: None,
            side: None,
            remap: None,
            footer: 0.0,
            footer_row: None,
            states_from_menu: false,
            menu_tap: None,
            sticker_face: None,
            dev_tape: None,
            about_face: None,
            about_back: false,
            about_flip: 0.0,
            ground: None,
            blur: None,
            wallpaper: None,
            random_wallpaper: RandomDraw::Unseen,
            battery_percent: slot_ui::Printed::default(),
            bolt: None,
            hud_bolt: None,
            net_faces: None,
            slot_faces: None,
            shelf_platform: slot_ui::Printed::default(),
            shelf_title: slot_ui::Printed::default(),
            shelf_note: slot_ui::Printed::default(),
            slot_name: SlotName::Idle,
            slot_letter: None,
            shelf_clock: slot_ui::Printed::default(),
            hud: Hud::new(),
            screen: 0.0,
            launched_dark: false,
            lift: 1.0,
            eject_overlay: 0.0,
            panel: (0, 0),
            game_ready: false,
            clock: 0.0,
            clock_keep: Keep::unknown(),
            power: None,
            dozed_at: 0,
            art_asleep: false,
            hardcore_game: HardcoreGame::Off,
            woke_on_press: false,
            suppress_power_until: 0,
            autosave_at: AUTOSAVE_MS,
            pending_save: None,
            card_writes,
            card_read_only: false,
            card_check_at: 0,
            battery_at: BATTERY_POLL_MS,
            charge_at: CHARGE_POLL_MS,
            headphones: false,
            headphones_at: 0,
            battery: None,
            last_led: None,
            wifi: None,
            wifi_view: WifiView::default(),
            bluetooth: None,
            bt_view: BtView::default(),
            cast: None,
            cast_view: CastView::default(),
            services: None,
            services_view: ServicesView::default(),
            updates: None,
            online_checked: false,
            cheevos_online: false,
            cheevos_sync_at: 0,
            cores_auto: false,
            baseos_auto: false,
            update_seen: false,
            upload: None,
            apps: None,
            music: None,
            updates_view: UpdatesView::default(),
            core_downloads: None,
            cores_view: CoresView::default(),
            scraper: None,
            scrape_view: ScrapeView::default(),
            romm: None,
            romm_view: RommView::default(),
            romm_conf: crate::romm::Conf::default(),
            romm_on_card: std::collections::HashSet::new(),
            romm_sync_due: true,
            romm_wifi_was_up: false,
            playtime: PlaytimeStore::default(),
            active_play: None,
            retroshelf: None,
            retroshelf_view: RetroshelfView::default(),
            retroshelf_conf: crate::retroshelf::Conf::default(),
            retroshelf_sync_due: true,
            all_carts,
            kiosk: KioskConfig::default(),
            esrb: HashMap::new(),
            esrb_manual: HashMap::new(),
            esrb_scraper: None,
            esrb_view: EsrbView::default(),
            search: None,
            hidden: slot_store::HiddenGames::default(),
            hidden_keys: Default::default(),
            hide_held: None,
            random: crate::random_game::RandomGame::new(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(1, |d| d.as_nanos() as u64),
            ),
            random_last: None,
            search_icons: HashMap::new(),
            labelled: 0,
            relabelled: Vec::new(),
            ss_state: SsState::Off,
            page_face: None,
            app_cart: String::new(),
            app_power: 0.0,
            keyboard_tex: None,
            trophy_textures: None,
            trophy_shelf: slot_ui::Shelf::new(Vec::new()),
            synced_seen: 0,
            rescan: Rescan::Idle,
            rescanned: None,
            sync_face: None,
            cheevo_lines: VecDeque::new(),
            cheevo_since: 0,
            cheevo_face: None,
            fps_text: None,
            fps_face: None,
            bios_report: Vec::new(),
            ra_sign_in: None,
            screenshot_due: false,
            studio: None,
            studio_art: crate::scrape::StudioArt::default(),
            studio_fetch_rx: None,
            studio_gen: 0,
            studio_session: 0,
            studio_face: None,
            studio_under: None,
            studio_chips: None,
            studio_texts: HashMap::new(),
            studio_legends: HashMap::new(),
            studio_browser: None,
            browser_faces: HashMap::new(),
            browser_tick: 0,
            browser_texts: HashMap::new(),
            browser_legends: HashMap::new(),
            browser_invalidated: Vec::new(),
            custom_core_rx: None,
            custom_core_note: None,
            loading: None,
            marked: false,
            playing_since: None,
            left_stick: false,
            reactive_led: ReactiveLed::default(),
            custom_cycle_sent: None,
            custom_cycle_ms: 0,
        }
    }

    pub fn boot(root: &Path) -> Self {
        Self::boot_marked(root, LoadingMark::from_env())
    }

    pub fn boot_marked(root: &Path, loading: Option<LoadingMark>) -> Self {
        crate::root::ensure(root);
        crate::boot_time::mark("root");
        // Before the cart left in can resume, or write its own resume over one brought in.
        crate::knulli::import(root);
        crate::pico8::stock_shelf(root);
        let mut carts = scan(root).unwrap_or_default();
        carts.extend(crate::apps::carts(root));
        crate::boot_time::mark("scan");
        let mut app = App::new(carts);
        app.root = Some(root.to_path_buf());
        app.loading = loading;
        app.state = read_slot_state(root);
        app.clock_keep = Keep::load(root);
        app.hostname = crate::baseos::configured_hostname(root);
        app.set_time_zone(TimeZone::detect());
        let wifi = Wifi::for_card(root);
        if app.state.wifi {
            wifi.turn_on();
        }
        app.wifi = Some(wifi);
        if crate::bluetooth::present() {
            let bluetooth = Bluetooth::for_card(root);
            if app.state.bluetooth {
                bluetooth.turn_on();
            }
            app.bluetooth = Some(bluetooth);
        }
        app.cast = Some(Cast::for_card(root));
        let services = Services::for_card(root);
        services.want(app.wanted());
        app.services = Some(services);
        app.updates = Some(Updates::for_card(root));
        app.core_downloads = Some(CoreDownloads::for_card(root));
        app.scraper = Some(Scraper::for_card(root));
        app.romm = Some(Romm::for_card(root));
        app.romm_conf = crate::romm::read(root);
        app.playtime = PlaytimeStore::read(root);
        app.retroshelf_conf = crate::retroshelf::read(root);
        app.retroshelf = Some(Retroshelf::for_card(root));
        app.ss_state = crate::scrape::ss_state(root);
        app.kiosk = read_kiosk_config(root);
        app.esrb = read_esrb_map(root);
        app.esrb_manual = read_manual_esrb_map(root);
        app.esrb_scraper = Some(EsrbScraper::for_card(root));
        app.hidden = slot_store::HiddenGames::read(root);
        app.refresh_hidden();
        if app.kiosk.active || !app.hidden_keys.is_empty() {
            app.apply_kiosk_filter();
        }
        app.restock_recents();
        app.restock_favorites();
        if let Some((at, i)) = app.remembered_seat() {
            app.shelf_at = at;
            app.shelves[at].1.select(i);
        } else if app.shelf_visible(RECENTS_AT) {
            app.shelf_at = RECENTS_AT;
        } else if app.shelves[app.shelf_at]
            .0
            .platform()
            .is_some_and(|p| app.state.is_shelf_hidden(p))
        {
            if let Some(at) = (0..app.shelves.len())
                .find(|&at| app.shelf_visible(at) && app.shelves[at].0 != Rack::Of(Platform::Apps))
                .or_else(|| (0..app.shelves.len()).find(|&at| app.shelf_visible(at)))
            {
                app.shelf_at = at;
            }
        }
        // A card that knows the time never asks for it, even if the player never confirmed it:
        // the mark is only there when some run knew the clock, and this boot puts it back.
        if app.state.clock_set || app.clock_keep.mark().is_some() {
            app.start();
            app.show_whats_new(root);
        } else {
            app.phase = clock_screen(system_secs(), 0, false);
        }
        app
    }

    fn start(&mut self) {
        if let Some(stem) = self.loading.as_ref().and_then(LoadingMark::left) {
            return self.start_after_a_crash(&stem);
        }
        let seated = if self.single_cart() {
            Some((self.shelf_at, 0))
        } else {
            let stem = self.state.cart.clone();
            let platform = self.state.cart_platform;
            stem.and_then(|stem| {
                let shelf = &self.shelf().carts;
                let here = shelf
                    .iter()
                    .position(|c| c.stem == stem && platform.is_none_or(|p| c.platform == p));
                here.map(|i| (self.shelf_at, i))
                    .or_else(|| self.seat_of(&stem, platform))
            })
        };
        self.phase = Phase::Shelf;
        match seated {
            Some((at, i)) => {
                self.shelf_at = at;
                self.shelf_mut().select(i);
                self.insert(false);
                if let Phase::Inserting { resumed, t, .. } = &mut self.phase {
                    *resumed = true;
                    *t = INSERT_S;
                }
            }
            None => {
                self.state.cart = None;
                self.state.cart_platform = None;
                self.slot_name = SlotName::Waiting;
            }
        }
    }

    fn start_after_a_crash(&mut self, stem: &str) {
        eprintln!("slot: {stem} took slot down while it was loading, starting on the shelf");
        if let Some(mark) = &self.loading {
            mark.clear();
        }
        self.phase = Phase::Shelf;
        let platform = self.state.cart_platform.or_else(|| {
            self.shelves
                .iter()
                .flat_map(|(_, s)| &s.carts)
                .find(|c| c.stem == stem)
                .map(|c| c.platform)
        });
        self.state.cart = None;
        self.state.cart_platform = None;
        self.slot_name = SlotName::Waiting;
        self.persist_soon();
        let (Some(root), Some(platform)) = (&self.root, platform) else {
            return;
        };
        // The state it went down on would take it down again.
        let core = slot_store::core_for_platform(root, stem, platform);
        let ring = StateRing::new(root, platform, core, stem);
        match ring.retire_resume(&format_stamp(self.wall_secs())) {
            Ok(Some(to)) => eprintln!("slot: resume: moved {stem}'s state to {}", to.display()),
            Ok(None) => {}
            Err(e) => eprintln!("slot: resume: could not move {stem}'s state aside: {e}"),
        }
    }

    /// Lets the mark go once the cart has played a while, or went back to the shelf.
    fn settle_loading_mark(&mut self) {
        if !self.marked {
            return;
        }
        let settled = match self.phase {
            Phase::Playing { .. } => {
                let since = *self.playing_since.get_or_insert(self.now());
                self.now().saturating_sub(since) >= SETTLED_MS
            }
            Phase::Shelf => true,
            _ => false,
        };
        if settled {
            self.clear_loading_mark();
        }
    }

    pub fn clear_loading_mark(&mut self) {
        if let Some(mark) = &self.loading {
            mark.clear();
        }
        self.marked = false;
        self.playing_since = None;
    }

    fn shelf(&self) -> &Shelf {
        &self.shelves[self.shelf_at].1
    }

    fn shelf_mut(&mut self) -> &mut Shelf {
        &mut self.shelves[self.shelf_at].1
    }

    fn switch_shelf(&mut self, by: i32) {
        let Some(to) = self.next_shelf(by) else {
            return;
        };
        self.shelf_mut().release_hold();
        self.play_held = None;
        self.shelf_at = to;
        self.shelf_platform = slot_ui::Printed::default();
        self.slot_letter = None;
        self.slot_name = SlotName::Waiting;
        self.letters_hold = None;
    }

    fn track_held_dir(&mut self, action: Action) {
        match action {
            Action::GbaDown(b @ (Btn::Up | Btn::Down | Btn::Left | Btn::Right)) => {
                if self.held_dir.map(|(held, ..)| held) != Some(b) {
                    self.held_dir = Some((b, self.now() + REPEAT_DELAY_MS, 0));
                }
            }
            Action::GbaDown(b @ (Btn::A | Btn::B | Btn::L1 | Btn::R1))
                if matches!(self.phase, Phase::Keyboard { .. }) =>
            {
                if self.held_dir.map(|(held, ..)| held) != Some(b) {
                    self.held_dir = Some((b, self.now() + REPEAT_DELAY_MS, 0));
                }
            }
            Action::GbaUp(b) if self.held_dir.is_some_and(|(held, ..)| held == b) => {
                self.held_dir = None;
            }
            _ => {}
        }
    }

    fn repeat_held_dir(&mut self) {
        let Some((btn, due, fired)) = self.held_dir else {
            return;
        };
        if self.now() < due {
            return;
        }
        if !self.repeats(btn) {
            self.held_dir = None;
            return;
        }
        self.held_dir = Some((btn, self.now() + repeat_gap(fired), fired + 1));
        self.apply(Action::GbaDown(btn));
    }

    fn repeats(&self, btn: Btn) -> bool {
        let vertical = matches!(btn, Btn::Up | Btn::Down);
        let direction = vertical || matches!(btn, Btn::Left | Btn::Right);
        if self.cheats_page.is_some() {
            return vertical;
        }
        if self.game_menu.is_some() {
            return false;
        }
        if self.shader_params.is_some() {
            return direction;
        }
        if let Phase::Keyboard { keys, .. } = &self.phase {
            return !keys.help() && (btn != Btn::A || keys.on_delete());
        }
        if !direction {
            return false;
        }
        match self.phase {
            Phase::SetClock { .. } => true,
            Phase::QuickMenu { .. }
            | Phase::Networks { .. }
            | Phase::Devices { .. }
            | Phase::Casting { .. }
            | Phase::Services { .. }
            | Phase::Updates { .. }
            | Phase::CoreDownloads { .. }
            | Phase::GameArt { .. }
            | Phase::Cores { .. }
            | Phase::Search { .. }
            | Phase::Kiosk { .. } => vertical,
            Phase::Info { .. } | Phase::StickLed(_) => direction,
            Phase::Trophies(ref t) => {
                if t.picker.is_some() {
                    vertical
                } else {
                    direction
                }
            }
            Phase::Shelf if self.letters_open() => direction,
            Phase::Shelf => vertical,
            Phase::Polaroids { .. } => !vertical,
            Phase::Playing { .. } => vertical && self.in_game_menu.is_some(),
            _ => false,
        }
    }

    fn jump_letter(&mut self, dir: i32) {
        let before = self.shelf().index;
        match dir > 0 {
            true => self.shelf_mut().jump_next_letter(),
            false => self.shelf_mut().jump_prev_letter(),
        }
        if self.shelf().index == before {
            return;
        }
        let Some(letter) = self.selected_stem().map(slot_store::initial) else {
            return;
        };
        if self.slot_letter != Some(letter) {
            self.shelf_platform = slot_ui::Printed::default();
        }
        self.slot_letter = Some(letter);
        self.slot_name = SlotName::Waiting;
    }

    fn letters_open(&self) -> bool {
        self.letters.as_ref().is_some_and(|p| !p.closing())
    }

    /// The letters on the shelf, opened by holding along it, so a long shelf is a jump away.
    /// A shelf filed under one letter has nothing to jump between.
    fn open_letters(&mut self) {
        let shelf = self.shelf();
        let letters = slot_ui::shelf_letters(shelf.carts.iter().map(Cart::shelf_name));
        if letters.len() < 2 {
            return;
        }
        let lit = shelf
            .carts
            .get(shelf.index)
            .map_or('#', |c| slot_store::initial(c.shelf_name()));
        self.letters = Some(LetterPicker::open(letters, lit, self.now()));
        // The press that opened them is still down: it neither scrolls on nor steps the letters.
        self.shelf_mut().release_hold();
        self.held_dir = None;
        self.play_held = None;
        self.cue(Sfx::Open);
    }

    fn letters_input(&mut self, action: Action) {
        let now = self.now();
        let Some(picker) = &mut self.letters else {
            return;
        };
        picker.touch(now);
        match action {
            Action::GbaDown(Btn::Left) | Action::ShelfLeft => picker.step(-1, now),
            Action::GbaDown(Btn::Right) | Action::ShelfRight => picker.step(1, now),
            Action::GbaDown(Btn::Up) => picker.rows(-1, now),
            Action::GbaDown(Btn::Down) => picker.rows(1, now),
            Action::GbaDown(Btn::A) | Action::Insert => {
                let letter = picker.lit();
                picker.close(now);
                self.jump_to_letter(letter);
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu | Action::GameMenu => picker.close(now),
            _ => {}
        }
    }

    /// Puts the shelf on the first cart filed under `letter` while the carts are faded away,
    /// with the letter where the system's name goes, as Up and Down do.
    fn jump_to_letter(&mut self, letter: char) {
        let Some(i) = self
            .shelf()
            .carts
            .iter()
            .position(|c| slot_store::initial(c.shelf_name()) == letter)
        else {
            return;
        };
        if i == self.shelf().index {
            return;
        }
        self.shelf_mut().select(i);
        if self.slot_letter != Some(letter) {
            self.shelf_platform = slot_ui::Printed::default();
        }
        self.slot_letter = Some(letter);
        self.slot_name = SlotName::Waiting;
    }

    /// Opens the letters once a direction has been held long enough, and puts them away once
    /// left alone, closed, or the shelf is gone.
    fn letters_timers(&mut self) {
        let now = self.now();
        if !self.on_shelf() {
            self.letters_hold = None;
            self.letters = None;
            return;
        }
        if let Some((_, since)) = self.letters_hold {
            if self.letters_open() {
                self.letters_hold = None;
            } else if now.saturating_sub(since) >= LETTERS_HOLD_MS {
                self.letters_hold = None;
                self.open_letters();
            }
        }
        if self.letters.as_ref().is_some_and(|p| p.idle(now)) {
            if let Some(picker) = &mut self.letters {
                picker.close(now);
            }
            self.cue(Sfx::Back);
        }
        if self.letters.as_ref().is_some_and(|p| p.finished(now)) {
            self.letters = None;
        }
    }

    /// How far the letters have taken the shelf's place, eased, 0 with them away.
    fn letters_level(&self) -> f32 {
        self.letters
            .as_ref()
            .map_or(0.0, |p| ease(p.openness(self.now())))
    }

    pub fn letter_picker(&self) -> Option<&LetterPicker> {
        self.letters.as_ref()
    }

    pub fn set_letter_faces(&mut self, faces: LetterFaces) {
        self.letter_faces = Some(faces);
    }

    /// The blurred picture behind the shelf, for the letters' glass, or None with none behind it.
    pub fn set_letter_frost(&mut self, frost: Option<TexId>) {
        self.letter_frost = frost;
    }

    fn slot_name_alpha(&self) -> f32 {
        let SlotName::Named(at) = self.slot_name else {
            return 0.0;
        };
        let t = self.now().saturating_sub(at);
        let level = if t < SLOT_NAME_IN_MS {
            t as f32 / SLOT_NAME_IN_MS as f32
        } else if t < SLOT_NAME_IN_MS + SLOT_NAME_HOLD_MS {
            1.0
        } else {
            let out = t - SLOT_NAME_IN_MS - SLOT_NAME_HOLD_MS;
            1.0 - (out as f32 / SLOT_NAME_OUT_MS as f32).min(1.0)
        };
        SLOT_NAME_ALPHA * ease(level)
    }

    fn shelf_visible(&self, at: usize) -> bool {
        let Some((rack, shelf)) = self.shelves.get(at) else {
            return false;
        };
        !shelf.carts.is_empty()
            && rack
                .platform()
                .is_none_or(|p| !self.state.is_shelf_hidden(p))
    }

    fn next_shelf(&self, by: i32) -> Option<usize> {
        let n = self.shelves.len() as i32;
        (1..n)
            .map(|step| (self.shelf_at as i32 + by * step).rem_euclid(n) as usize)
            .find(|at| self.shelf_visible(*at))
    }

    fn remembered_seat(&self) -> Option<(usize, usize)> {
        let key = self.state.shelf.as_deref()?;
        let cart = self.state.shelf_cart.as_ref()?;
        let at = self.shelves.iter().position(|(r, _)| r.key() == key)?;
        if !self.shelf_visible(at) {
            return None;
        }
        let i = self.shelves[at]
            .1
            .carts
            .iter()
            .position(|c| c.platform == cart.platform && c.stem == cart.stem)?;
        Some((at, i))
    }

    fn remember_shelf(&mut self) {
        let Some(cart) = self.shelf().carts.get(self.shelf().index) else {
            return;
        };
        self.state.shelf_cart = Some(Recent {
            platform: cart.platform,
            stem: cart.stem.clone(),
        });
        self.state.shelf = Some(self.shelves[self.shelf_at].0.key());
        self.persist();
    }

    fn seat_of(&self, stem: &str, platform: Option<Platform>) -> Option<(usize, usize)> {
        self.shelves
            .iter()
            .enumerate()
            .filter(|(_, (r, _))| {
                platform.is_none_or(|want| r.platform().is_none_or(|p| p == want))
            })
            .find_map(|(at, (_, shelf))| {
                shelf
                    .carts
                    .iter()
                    .position(|c| c.stem == stem && platform.is_none_or(|p| c.platform == p))
                    .map(|i| (at, i))
            })
    }

    pub fn confirm_clock(&mut self) {
        let Phase::SetClock {
            picker,
            seed,
            from_menu,
        } = &self.phase
        else {
            return;
        };
        let (mut moved, mut offset, from_menu) =
            (picker.secs() - *seed, picker.offset_min(), *from_menu);
        // In a time zone the offset is the zone's, not the picker's: the picker's own offset
        // would move the time it says by the difference.
        if self.zone.is_some() {
            let zone = self.wall_offset_secs() / 60;
            moved += (offset - zone) * 60;
            offset = zone;
        }
        let utc = self.utc_secs() + moved;
        if let Some(power) = &mut self.power {
            power.set_clock(utc);
        }
        if let Some(root) = self.root.clone() {
            self.clock_keep.sure(&root, utc);
        }
        self.state.utc_offset_min = offset as i16;
        self.state.clock_set = true;
        self.persist();
        if from_menu {
            self.phase = Phase::QuickMenu {
                row: QuickRow::DateTime,
            };
        } else {
            self.start();
        }
    }

    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    pub fn wall_secs(&self) -> i64 {
        self.utc_secs() + self.wall_offset_secs()
    }

    /// How far the wall clock is ahead of UTC: the time zone's at this moment, which moves with
    /// summer time, or else the offset the player set.
    fn wall_offset_secs(&self) -> i64 {
        match &self.zone {
            Some(zone) => zone.offset_secs(self.utc_secs()),
            None => i64::from(self.state.utc_offset_min) * 60,
        }
    }

    /// Lets the device's time zone be picked, if it has one, and has the clocks follow it.
    pub fn set_time_zone(&mut self, zone: Option<TimeZone>) {
        if let Some(zone) = &zone {
            zone.enable();
        }
        self.zone = zone;
    }

    fn open_time_zone(&mut self) {
        if let Some(zone) = &self.zone {
            self.side = Some(SidePage::Zones(ZonePicker::new(zone)));
        }
    }

    /// The notes of the release this start is the first of, if the card kept any.
    fn show_whats_new(&mut self, root: &Path) {
        if let Some((version, notes)) = crate::release_notes::due(root) {
            crate::release_notes::mark_shown(root, &version);
            self.open_notes(&format!("What's new in {version}"), &notes);
        }
    }

    fn open_notes(&mut self, title: &str, markdown: &str) {
        let text = crate::release_notes::plain(markdown);
        self.side = Some(SidePage::Notes(Notes::new(title, &text)));
    }

    /// A press on the page over the others: a pick is made, or the page closes.
    fn side_input(&mut self, action: Action) {
        let Some(side) = &mut self.side else {
            return;
        };
        match side.input(action) {
            Step::Stay => {}
            Step::Close => self.side = None,
            Step::Pick(name) => {
                let Some(zone) = &self.zone else {
                    return;
                };
                let set = zone.set(&name);
                let offset = zone.offset_secs(self.utc_secs()) / 60;
                match (set, &mut self.side) {
                    (Ok(()), _) => {
                        // Kept in step, for a card that is later run where there is no zone.
                        self.state.utc_offset_min = offset as i16;
                        self.persist();
                        self.side = None;
                    }
                    (Err(e), Some(SidePage::Zones(picker))) => picker.note = Some(e),
                    _ => {}
                }
            }
        }
    }

    fn utc_secs(&self) -> i64 {
        self.power.as_ref().map_or_else(system_secs, |p| p.now())
    }

    pub fn picker(&self) -> Option<&ClockPicker> {
        match &self.phase {
            Phase::SetClock { picker, .. } => Some(picker),
            _ => None,
        }
    }

    pub fn quick_menu(&self) -> Option<QuickRow> {
        match self.phase {
            Phase::QuickMenu { row } => Some(row),
            _ => None,
        }
    }
    pub fn boot_logo_label(&self) -> &str {
        crate::bootlogo::label(&self.state.boot_logo)
    }

    pub fn hostname_label(&self) -> &str {
        &self.hostname
    }

    pub fn set_extra_setting_faces(&mut self, hostname: bool, faces: [(TexId, u32, u32); 2]) {
        if hostname {
            self.quick_hostname_faces = Some(faces);
        } else {
            self.quick_boot_logo_faces = Some(faces);
        }
    }
    pub fn standby_timeout(&self) -> std::time::Duration {
        if self.state.power_off_after == 0 {
            std::time::Duration::MAX
        } else {
            std::time::Duration::from_secs(u64::from(self.state.power_off_after) * 60)
        }
    }

    fn select_boot_logo(&mut self, choice: String) {
        self.logo_cursor = Some(choice.clone());
        if self.logo_job.is_some() {
            self.logo_queue.push_back(choice);
            return;
        }
        let Some(root) = self.root.clone() else {
            return;
        };
        let (tx, rx) = std::sync::mpsc::channel();
        match std::thread::Builder::new()
            .name("slot-bootlogo".into())
            .spawn(move || {
                let result = crate::bootlogo::select(&root, &choice).map_err(|e| e.to_string());
                let _ = tx.send((choice, result));
            }) {
            Ok(_) => self.logo_job = Some(rx),
            Err(e) => self.cheevo_line(format!("Could not change the boot logo: {e}")),
        }
    }

    pub fn in_game_menu(&self) -> Option<QuickRow> {
        self.in_game_menu
    }

    pub fn in_game_hidden(&self) -> Vec<QuickRow> {
        let platform = self.playing_platform();
        let no_bezel = self.bezel_choices(platform).len() < 2;
        let mut hidden = Vec::new();
        if !self.shader_has_params(platform) {
            hidden.push(QuickRow::ShaderParams);
        }
        if !self.palette_live {
            hidden.push(QuickRow::Palette);
        }
        // Over the whole screen there is no room left for a bezel.
        if no_bezel || self.fills_panel(platform) {
            hidden.push(QuickRow::Bezel);
        }
        if platform.spec().native || !self.offers_scale(platform) {
            hidden.push(QuickRow::Scale);
        }
        if self.stretch_choices(platform).len() < 2 {
            hidden.push(QuickRow::Stretch);
        }
        if !self.has_save_backups || self.hardcore() || self.link_active() {
            hidden.push(QuickRow::SaveBackups);
        }
        if self.disks.0 < 2 {
            hidden.push(QuickRow::Disc);
        }
        // Hardcore achievements disallow cheats, and native Ports/Apps have no libretro core.
        if self.hardcore() || platform.spec().native {
            hidden.push(QuickRow::Cheats);
        }
        if !self.state.wifi {
            hidden.push(QuickRow::PlayCast);
        }
        hidden
    }

    /// What the running core says of its discs: how many, and which is in the drive.
    pub fn set_disks(&mut self, count: u32, index: u32) {
        if self.disc_pending.is_none() {
            self.disks = (count, index);
        }
    }

    pub fn take_disc(&mut self) -> Option<u32> {
        self.disc_pending.take()
    }

    pub fn gb_palette_label(&self) -> &'static str {
        self.state.gb_palette.label()
    }

    pub fn set_quick_palette_faces(&mut self, dim: (TexId, u32, u32), lit: (TexId, u32, u32)) {
        self.quick_palette_faces = Some([dim, lit]);
    }

    fn playing_row(&self, row: QuickRow) -> QuickRow {
        let platform = self.playing_platform();
        match row {
            QuickRow::Shader => QuickRow::ShaderOf(platform),
            QuickRow::ShaderParams => QuickRow::ShaderParamsOf(platform),
            QuickRow::ColourCorrection => QuickRow::ColourCorrectionOf(platform),
            QuickRow::Bezel => QuickRow::BezelOf(platform),
            QuickRow::Scale => QuickRow::ScaleOf(platform),
            QuickRow::Stretch => QuickRow::StretchOf(platform),
            QuickRow::Blending => QuickRow::BlendingOf(platform),
            QuickRow::PlaySaturation => QuickRow::Saturation,
            QuickRow::PlayContrast => QuickRow::Contrast,
            row => row,
        }
    }

    pub fn quick_value(&self, row: QuickRow) -> Option<QuickValue> {
        match row {
            QuickRow::SleepAfter | QuickRow::PowerOffAfter => {
                let minutes = if row == QuickRow::SleepAfter {
                    self.state.sleep_after
                } else {
                    self.state.power_off_after
                };
                Some(match minutes {
                    1 => QuickValue::Min1,
                    3 => QuickValue::Min3,
                    5 => QuickValue::Min5,
                    10 => QuickValue::Min10,
                    30 => QuickValue::Min30,
                    _ if row == QuickRow::SleepAfter => QuickValue::Off,
                    _ => QuickValue::Never,
                })
            }
            QuickRow::BootLogo | QuickRow::Hostname => None,
            QuickRow::Shader
            | QuickRow::ColourCorrection
            | QuickRow::Scale
            | QuickRow::Stretch
            | QuickRow::PlaySaturation
            | QuickRow::PlayContrast
            | QuickRow::Blending => self.quick_value(self.playing_row(row)),
            QuickRow::ShaderParams | QuickRow::ShaderParamsOf(_) => None,
            QuickRow::ScaleOf(p) => Some(QuickValue::scale(self.drawn_scale(p))),
            QuickRow::StretchOf(p) => Some(QuickValue::stretch(self.resolved_stretch(p))),
            QuickRow::Saturation => QuickValue::level(self.state.saturation),
            QuickRow::Contrast => QuickValue::level(self.state.contrast),
            QuickRow::FastForward => QuickValue::speed(self.state.ff_speed),
            QuickRow::FastForwardSound => Some(QuickValue::flag(self.state.ff_sound)),
            QuickRow::ColourCorrectionOf(p) => {
                Some(QuickValue::flag(self.state.screen(p).colour_correction))
            }
            QuickRow::GbPalettes => Some(QuickValue::flag(self.state.gb_palettes)),
            QuickRow::Disc => QuickValue::disc(self.disks.1),
            QuickRow::ShaderOf(p) => Some(shader_value(self.state.screen(p).shader)),
            QuickRow::BlendingOf(p) => Some(match self.state.screen(p).blending {
                Blending::Off => QuickValue::Off,
                Blending::Mix => QuickValue::Mix,
                Blending::Ghosting => QuickValue::Ghosting,
            }),
            QuickRow::Rumble => Some(QuickValue::flag(self.state.rumble)),
            QuickRow::DpadStick => Some(QuickValue::flag(self.state.dpad_stick)),
            QuickRow::ShowFps => Some(QuickValue::flag(self.state.show_fps)),
            QuickRow::LeftStick => Some(QuickValue::flag(self.state.left_stick_dpad)),
            QuickRow::Controls | QuickRow::Cheats => None,
            QuickRow::AutoCores => Some(QuickValue::flag(self.state.auto_cores)),
            QuickRow::ArtAsleep => Some(QuickValue::flag(self.state.art_asleep)),
            QuickRow::Hardcore => Some(QuickValue::flag(self.state.hardcore)),
            QuickRow::EjectSave => Some(QuickValue::flag(self.state.eject_save)),
            QuickRow::Turbo => Some(QuickValue::flag(self.state.turbo)),
            QuickRow::Rewind => Some(QuickValue::flag(self.state.rewind)),
            QuickRow::RunAhead => QuickValue::frames(self.state.runahead),
            QuickRow::MenuSounds => Some(QuickValue::flag(self.state.menu_sounds)),
            QuickRow::Haptics => Some(QuickValue::flag(self.state.haptics)),
            QuickRow::StickLed => Some(QuickValue::stick_led(self.state.stick_led)),
            QuickRow::StickLedColor => {
                Some(QuickValue::stick_led_color(self.state.stick_led_color))
            }
            QuickRow::TvSound => Some(QuickValue::flag(self.state.tv_sound)),
            QuickRow::Clock => Some(match self.state.clock_12h {
                true => QuickValue::Hours12,
                false => QuickValue::Hours24,
            }),
            QuickRow::Recents => Some(if self.state.show_recents {
                QuickValue::Show
            } else {
                QuickValue::Hide
            }),
            QuickRow::ShowHidden => Some(if self.state.show_hidden {
                QuickValue::Show
            } else {
                QuickValue::Hide
            }),
            QuickRow::ShowTitles => Some(if self.state.show_titles {
                QuickValue::Show
            } else {
                QuickValue::Hide
            }),
            QuickRow::BatteryDisplay => Some(match self.state.battery_display {
                BatteryDisplay::Both => QuickValue::Both,
                BatteryDisplay::Icon => QuickValue::Icon,
                BatteryDisplay::Percent => QuickValue::Percentage,
            }),
            QuickRow::WallpaperTint => Some(match self.state.wallpaper_tint {
                WallpaperTint::Off => QuickValue::Off,
                WallpaperTint::Low => QuickValue::Low,
                WallpaperTint::Medium => QuickValue::Medium,
                WallpaperTint::High => QuickValue::High,
            }),
            QuickRow::ScreenOf(p) => Some(if self.state.is_shelf_hidden(p) {
                QuickValue::Hide
            } else {
                QuickValue::Show
            }),
            QuickRow::DateTime
            | QuickRow::TimeZone
            | QuickRow::Theme
            | QuickRow::About
            | QuickRow::Screen
            | QuickRow::Game
            | QuickRow::General
            | QuickRow::Wallpaper
            | QuickRow::Resume
            | QuickRow::States
            | QuickRow::SaveBackups
            | QuickRow::Settings
            | QuickRow::ExitGame
            | QuickRow::PlayScreen
            | QuickRow::PlayGameplay
            | QuickRow::Palette
            | QuickRow::BezelOf(_)
            | QuickRow::Network
            | QuickRow::Online
            | QuickRow::WifiNetworks
            | QuickRow::Bezel => None,
            QuickRow::Wifi => Some(QuickValue::flag(self.state.wifi)),
            QuickRow::Bluetooth => Some(QuickValue::flag(self.state.bluetooth)),
            QuickRow::BtDevices
            | QuickRow::Cast
            | QuickRow::Upload
            | QuickRow::PlayCast
            | QuickRow::Services
            | QuickRow::Updates
            | QuickRow::Cores
            | QuickRow::Bios
            | QuickRow::GameArt
            | QuickRow::Romm
            | QuickRow::Achievements
            | QuickRow::TrophyRoom
            | QuickRow::Retroshelf
            | QuickRow::Playtime
            | QuickRow::CartStudio
            | QuickRow::Kiosk
            | QuickRow::Power
            | QuickRow::Restart
            | QuickRow::ShutDown
            | QuickRow::StickLedSequence
            | QuickRow::Reload => None,
        }
    }

    pub fn set_quick_menu_faces(&mut self, faces: QuickMenuFaces) {
        self.quick_menu_faces = Some(faces);
    }

    pub fn set_quick_clock_faces(&mut self, dim: (TexId, u32, u32), lit: (TexId, u32, u32)) {
        self.quick_clock_faces = Some([dim, lit]);
    }

    pub fn set_quick_wallpaper_faces(&mut self, dim: (TexId, u32, u32), lit: (TexId, u32, u32)) {
        self.quick_wallpaper_faces = Some([dim, lit]);
    }

    pub fn set_quick_bezel_faces(
        &mut self,
        platform: Platform,
        dim: (TexId, u32, u32),
        lit: (TexId, u32, u32),
    ) {
        self.quick_bezel_faces[platform.index()] = Some([dim, lit]);
    }

    pub fn set_quick_shader_faces(
        &mut self,
        platform: Platform,
        faces: Option<[(TexId, u32, u32); 2]>,
    ) {
        self.quick_shader_faces[platform.index()] = faces;
    }

    pub fn shader_files(&self) -> Vec<String> {
        self.root().map(crate::shader::list).unwrap_or_default()
    }

    /// The shader file a platform's game is drawn with, if any.
    pub fn custom_shader(&self, platform: Platform) -> Option<&str> {
        self.state.screen(platform).custom_shader.as_deref()
    }

    /// Steps through the built-in shaders, then the files in `Shaders`.
    fn cycle_shader(&mut self, platform: Platform, right: bool) {
        let builtins = platform.spec().shaders;
        let files = self.shader_files();
        let screen = self.state.screen_mut(platform);
        let n = builtins.len() + files.len();
        if n == 0 {
            return;
        }
        let at = match &screen.custom_shader {
            Some(name) => files
                .iter()
                .position(|f| f == name)
                .map(|i| builtins.len() + i),
            None => builtins.iter().position(|s| *s == screen.shader),
        }
        .unwrap_or(0);
        let to = if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        };
        match to.checked_sub(builtins.len()) {
            Some(file) => screen.custom_shader = Some(files[file].clone()),
            None => {
                screen.custom_shader = None;
                screen.shader = builtins[to];
            }
        }
        self.shader_params_rev = self.shader_params_rev.wrapping_add(1);
    }

    pub fn shader_params_rev(&self) -> u64 {
        self.shader_params_rev
    }

    pub fn shader_param_specs(&self, platform: Platform) -> Vec<ShaderParam> {
        let Some(name) = self.custom_shader(platform) else {
            return Vec::new();
        };
        let Some(root) = self.root() else {
            return Vec::new();
        };
        let mtime = root
            .join(crate::shader::DIR)
            .join(name)
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok());
        let mut cache = self
            .shader_params_cache
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((cached_mtime, params)) = cache.get(name) {
            if *cached_mtime == mtime {
                return params.clone();
            }
        }
        let params = crate::shader::load(root, name)
            .map(|l| l.parameters)
            .unwrap_or_default();
        cache.insert(name.to_owned(), (mtime, params.clone()));
        params
    }

    pub fn shader_has_params(&self, platform: Platform) -> bool {
        !self.shader_param_specs(platform).is_empty()
    }

    pub fn shader_param_overrides(&self, platform: Platform) -> Vec<(String, f32)> {
        let Some(name) = self.custom_shader(platform) else {
            return Vec::new();
        };
        let Some(root) = self.root() else {
            return Vec::new();
        };
        let params = self.shader_param_specs(platform);
        if params.is_empty() {
            return Vec::new();
        }
        crate::shader::read_values(root, name, &params)
    }

    fn open_shader_params(&mut self, platform: Platform, over_game: bool) {
        let Some(name) = self.custom_shader(platform).map(str::to_owned) else {
            return;
        };
        let Some(root) = self.root() else {
            return;
        };
        let params = self.shader_param_specs(platform);
        if params.is_empty() {
            return;
        }
        let values = crate::shader::read_values(root, &name, &params)
            .into_iter()
            .map(|(_, v)| v)
            .collect();
        if over_game {
            self.in_game_menu = None;
        }
        self.shader_params = Some(ShaderParamsModal {
            platform,
            shader: name,
            params,
            values,
            cursor: 0,
        });
    }

    fn shader_params_input(&mut self, action: Action) {
        let (Some(modal), Some(root)) = (&mut self.shader_params, self.root.clone()) else {
            return;
        };
        let n = modal.params.len();
        if n == 0 {
            self.shader_params = None;
            return;
        }
        let mut changed = false;
        match action {
            Action::GbaDown(Btn::Up) => {
                modal.cursor = (modal.cursor + n - 1) % n;
            }
            Action::GbaDown(Btn::Down) => {
                modal.cursor = (modal.cursor + 1) % n;
            }
            Action::GbaDown(Btn::Left) | Action::ShelfLeft => {
                let p = &modal.params[modal.cursor];
                let v = crate::shader::step_value(p, modal.values[modal.cursor], -1);
                modal.values[modal.cursor] = v;
                if let Err(e) = crate::shader::write_value(&root, &modal.shader, p, v) {
                    eprintln!("slot: shader param: {e}");
                }
                changed = true;
            }
            Action::GbaDown(Btn::Right) | Action::ShelfRight | Action::GbaDown(Btn::A) => {
                let p = &modal.params[modal.cursor];
                let v = crate::shader::step_value(p, modal.values[modal.cursor], 1);
                modal.values[modal.cursor] = v;
                if let Err(e) = crate::shader::write_value(&root, &modal.shader, p, v) {
                    eprintln!("slot: shader param: {e}");
                }
                changed = true;
            }
            Action::GbaDown(Btn::X) => {
                let p = &modal.params[modal.cursor];
                modal.values[modal.cursor] = p.default;
                if let Err(e) = crate::shader::write_value(&root, &modal.shader, p, p.default) {
                    eprintln!("slot: shader param: {e}");
                }
                changed = true;
            }
            Action::GbaDown(Btn::Y) => {
                for (p, v) in modal.params.iter().zip(modal.values.iter_mut()) {
                    *v = p.default;
                }
                if let Err(e) = crate::shader::reset_all(&root, &modal.shader) {
                    eprintln!("slot: shader reset: {e}");
                }
                changed = true;
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                let platform = modal.platform;
                self.shader_params = None;
                if matches!(self.phase, Phase::Playing { .. }) {
                    self.in_game_menu = Some(QuickRow::ShaderParams);
                } else {
                    self.phase = Phase::QuickMenu {
                        row: QuickRow::ShaderParamsOf(platform),
                    };
                }
                return;
            }
            _ => {}
        }
        if changed {
            self.shader_params_rev = self.shader_params_rev.wrapping_add(1);
        }
    }

    fn shader_params_page(&self, modal: &ShaderParamsModal) -> ListPage {
        let title = Path::new(&modal.shader)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&modal.shader)
            .to_owned();
        ListPage {
            title,
            status: "Shader Parameters".into(),
            cursor: modal.cursor.min(modal.params.len().saturating_sub(1)),
            rows: modal
                .params
                .iter()
                .zip(modal.values.iter())
                .map(|(p, &v)| ListRow {
                    label: p.label.clone(),
                    detail: crate::shader::format_param(v, p.step),
                    bars: None,
                    icon: None,
                })
                .collect(),
            legends: vec![
                back_legend(),
                Legend::new(ButtonLegend::Right, "Adjust"),
                Legend::new(ButtonLegend::X, "Reset"),
                Legend::new(ButtonLegend::Y, "Reset All"),
            ],
        }
    }

    pub fn bezel_files(&self, platform: Platform) -> Vec<String> {
        self.root()
            .map(|root| crate::bezel::choices(root, platform, self.panel))
            .unwrap_or_default()
    }

    fn bezel_choices(&self, platform: Platform) -> Vec<BezelPick> {
        let mut choices = vec![BezelPick::None];
        let blocked_square = slot_gfx::square(self.panel) && self.game_layout_of(platform).panel;
        if platform.spec().bezels && !blocked_square {
            choices.push(BezelPick::Default);
        }
        if self.framed_panel() && !self.game_layout_of(platform).panel {
            choices.push(BezelPick::Ags102);
        }
        let scale = self.resolved_scale(platform);
        choices.extend(
            self.bezel_files(platform)
                .into_iter()
                .filter(|name| slot_store::bezel_scale(name).is_none_or(|s| s == scale))
                .map(BezelPick::File),
        );
        choices
    }

    fn bezel_pick(&mut self, platform: Platform) -> &mut BezelPick {
        &mut self.state.screen_mut(platform).bezel
    }

    pub fn resolved_bezel(&self, platform: Platform) -> BezelPick {
        let pick = &self.state.screen(platform).bezel;
        let blocked_square = slot_gfx::square(self.panel) && self.game_layout_of(platform).panel;
        // Nothing picked: the system's own frame where a 4:3 panel has one for it. The AGS-102
        // frame is only ever what was picked.
        if *pick == BezelPick::Auto {
            return match self.framed_panel() && platform.spec().bezels && !blocked_square {
                true => BezelPick::Default,
                false => BezelPick::None,
            };
        }
        // As bezel_choices would have it, without listing the folders every frame.
        let offered = match pick {
            BezelPick::None | BezelPick::Auto => true,
            BezelPick::Default => platform.spec().bezels && !blocked_square,
            BezelPick::Ags102 => self.framed_panel() && !self.game_layout_of(platform).panel,
            BezelPick::File(name) => {
                let scale = self.resolved_scale(platform);
                slot_store::bezel_scale(name).is_none_or(|s| s == scale)
                    && self.root().is_some_and(|root| {
                        crate::bezel::find(root, platform, name, self.panel).is_some()
                    })
            }
        };
        if offered {
            return pick.clone();
        }
        if *pick == BezelPick::Ags102
            && self.framed_panel()
            && platform.spec().bezels
            && !blocked_square
        {
            return BezelPick::Default;
        }
        if let BezelPick::File(name) = pick {
            let scale = self.resolved_scale(platform);
            if let (Some(swapped), Some(root)) =
                (slot_store::bezel_for_scale(name, scale), self.root())
            {
                if crate::bezel::find(root, platform, &swapped, self.panel).is_some() {
                    return BezelPick::File(swapped);
                }
            }
        }
        BezelPick::None
    }

    fn cycle_bezel(&mut self, platform: Platform, right: bool) {
        let choices = self.bezel_choices(platform);
        let key = self.resolved_bezel(platform).key();
        let at = choices.iter().position(|c| c.key() == key).unwrap_or(0);
        let n = choices.len();
        *self.bezel_pick(platform) = choices[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
        .clone();
    }

    pub fn sp_frame(&self) -> bool {
        self.resolved_bezel(self.playing_platform()) == BezelPick::Ags102
            && !self.game_layout().panel
    }

    pub fn set_game_bezel(&mut self, tex: Option<TexId>) {
        self.game_bezel = tex;
    }

    pub fn set_game_overlay(&mut self, on: bool) {
        self.game_overlay = on;
    }

    /// Whether the game is drawn in its bezel's window, the bezel over the whole screen: while
    /// it is played, and the picture does not stretch or fill the panel.
    pub fn overlay_shown(&self) -> bool {
        self.game_overlay && !self.picture_fills() && matches!(self.phase, Phase::Playing { .. })
    }

    pub fn shown_game_bezel(&self) -> Option<TexId> {
        if !self.playing_platform().spec().bezels || self.picture_fills() {
            return None;
        }
        if self.resolved_bezel(self.playing_platform()) == BezelPick::Default
            && self.bezel_art().is_none()
        {
            return None;
        }
        self.game_bezel
    }

    pub fn bezel_art(&self) -> Option<BezelArt> {
        if !self.playing_platform().spec().bezels || self.picture_fills() {
            return None;
        }
        if slot_gfx::square(self.panel) && self.game_layout().panel {
            return None;
        }
        let gba = self.playing_platform() == Platform::Gba;
        match (self.picture().0, self.framed_panel()) {
            (Sizing::Band, _) => Some(BezelArt::Default),
            _ if gba => None,
            (Sizing::Integer, false) => Some(BezelArt::Default),
            (Sizing::Integer, true) => Some(BezelArt::Integer4x3),
            (Sizing::Fit, false) => Some(BezelArt::Fit3x2),
            (Sizing::Fit, true) => Some(BezelArt::Fit4x3),
            (Sizing::Panel, _) => None,
        }
    }

    pub fn game_bezel_size(&self) -> (u32, u32) {
        match self.game_layout().panel && self.framed_panel() {
            true => self.panel,
            false => (OUT_W, OUT_H),
        }
    }

    pub fn wallpaper_files(&self) -> Vec<String> {
        self.root().map(crate::wallpaper::list).unwrap_or_default()
    }

    pub fn wallpaper(&self) -> WallpaperPick {
        self.state.wallpaper.clone()
    }

    pub fn resolved_wallpaper(&self) -> WallpaperPick {
        match &self.state.wallpaper {
            WallpaperPick::File(name) if !self.wallpaper_files().iter().any(|n| n == name) => {
                WallpaperPick::Default
            }
            other => other.clone(),
        }
    }

    pub fn shown_wallpaper(&mut self) -> Option<String> {
        match self.resolved_wallpaper() {
            WallpaperPick::File(name) => Some(name),
            WallpaperPick::Random => self.random_wallpaper(),
            _ => None,
        }
    }

    fn random_wallpaper(&mut self) -> Option<String> {
        if matches!(self.random_wallpaper, RandomDraw::Unseen) {
            let seed = self.wall_secs().unsigned_abs();
            let pick = self
                .root()
                .and_then(|root| crate::wallpaper::pick(root, seed))
                .and_then(|path| Some(path.file_name()?.to_str()?.to_owned()));
            self.random_wallpaper = pick.map_or(RandomDraw::Bare, RandomDraw::Pick);
        }
        match &self.random_wallpaper {
            RandomDraw::Pick(name) => Some(name.clone()),
            _ => None,
        }
    }

    fn cycle_wallpaper(&mut self, right: bool) {
        let mut choices = vec![
            WallpaperPick::None,
            WallpaperPick::Random,
            WallpaperPick::Default,
            WallpaperPick::Blur,
        ];
        choices.extend(self.wallpaper_files().into_iter().map(WallpaperPick::File));
        let key = self.resolved_wallpaper().key();
        let at = choices.iter().position(|c| c.key() == key).unwrap_or(2);
        let n = choices.len();
        let next = if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        };
        self.state.wallpaper = choices[next].clone();
    }

    fn menu_ground(&self) -> Option<TexId> {
        match &self.state.wallpaper {
            WallpaperPick::None => None,
            WallpaperPick::Default | WallpaperPick::Blur => self.blur.or(self.ground),
            WallpaperPick::Random if !self.random_drawn() => self.blur.or(self.ground),
            WallpaperPick::File(_) | WallpaperPick::Random => self.wallpaper.or(self.ground),
        }
    }

    /// The room's lines under what is in hand, in the shelf's own place and type.
    fn draw_trophy_labels(&self, alpha: f32, out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        draw_slot_name_above(canvas, self.shelf_note, 2, alpha, out);
        draw_slot_name_above(canvas, self.shelf_platform, 1, alpha, out);
        slot_ui::draw_slot_title(canvas, self.shelf_title, alpha, out);
    }

    /// Which picture is behind the shelf: the wallpaper picked, or the default one standing in
    /// while it is not ready.
    pub fn shown_ground(&self) -> Option<Ground> {
        let default = self.ground.map(|_| Ground::Default);
        match &self.state.wallpaper {
            WallpaperPick::None => None,
            WallpaperPick::Default => default,
            WallpaperPick::Random if !self.random_drawn() => default,
            WallpaperPick::Blur => self.blur.map(|_| Ground::Blur).or(default),
            WallpaperPick::File(_) | WallpaperPick::Random => {
                self.wallpaper.map(|_| Ground::Own).or(default)
            }
        }
    }

    fn draw_background(&self, out: &mut Vec<Draw>) {
        let face = self.shown_ground().and_then(|g| match g {
            Ground::Default => self.ground,
            Ground::Blur => self.blur,
            Ground::Own => self.wallpaper,
        });
        draw_ground(self.canvas(), face, out);
        let alpha = tint_alpha(self.state.wallpaper_tint);
        if alpha > 0.0 && self.own_wallpaper_shown() {
            out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w: self.canvas().w,
                h: self.canvas().h,
                colour: [0.0, 0.0, 0.0, alpha],
            });
        }
    }

    fn own_wallpaper_shown(&self) -> bool {
        match self.state.wallpaper {
            WallpaperPick::File(_) => self.wallpaper.is_some(),
            WallpaperPick::Random => self.random_drawn() && self.wallpaper.is_some(),
            _ => false,
        }
    }

    pub fn hidden_rows(&self) -> Vec<QuickRow> {
        let own = matches!(
            self.state.wallpaper,
            WallpaperPick::File(_) | WallpaperPick::Random
        );
        // A disc is only swapped from inside a game.
        let mut hidden = vec![QuickRow::Disc, QuickRow::Cheats];
        // TrimUI's A133P handhelds boot through stock firmware, so the BaseOS boot logo does not apply.
        if crate::pak::CHIP == "a133p" {
            hidden.push(QuickRow::BootLogo);
        }
        if self.zone.is_none() {
            hidden.push(QuickRow::TimeZone);
        }
        if !self.state.wifi {
            hidden.extend([QuickRow::WifiNetworks, QuickRow::Cast, QuickRow::Upload]);
        }
        match self.bluetooth.is_some() {
            true if !self.state.bluetooth => hidden.push(QuickRow::BtDevices),
            true => {}
            false => hidden.extend([QuickRow::Bluetooth, QuickRow::BtDevices]),
        }
        if !own {
            hidden.push(QuickRow::WallpaperTint);
        }
        if !self.left_stick {
            hidden.push(QuickRow::LeftStick);
        }
        if !self.power.as_ref().is_some_and(Power::has_stick_led) {
            hidden.push(QuickRow::StickLed);
        }
        if !self.power.as_ref().is_some_and(Power::has_stick_led_color)
            || !self.state.stick_led.uses_color()
        {
            hidden.push(QuickRow::StickLedColor);
        }
        if !self.power.as_ref().is_some_and(Power::has_stick_led_color)
            || self.state.stick_led != slot_store::StickLedMode::CustomCycle
        {
            hidden.push(QuickRow::StickLedSequence);
        }
        if !self.external_display {
            hidden.push(QuickRow::TvSound);
        }
        if !self.can_open_studio_browser() {
            hidden.push(QuickRow::CartStudio);
        }
        // The Game Boy family's pages are always there; another system's only once the card
        // holds a game for it.
        hidden.extend(
            Platform::ALL
                .into_iter()
                .filter(|p| p.spec().native && !self.has_games(*p))
                .map(QuickRow::ScreenOf),
        );
        // A platform with nothing past None to pick has no Bezel row. One whose page is hidden
        // is not asked, which keeps the folders from being listed for every system.
        for platform in Platform::ALL {
            if matches!(platform, Platform::Ports | Platform::Apps)
                || hidden.contains(&QuickRow::ScreenOf(platform))
            {
                continue;
            }
            if !self.shader_has_params(platform) {
                hidden.push(QuickRow::ShaderParamsOf(platform));
            }
            if self.bezel_choices(platform).len() < 2 || self.fills_panel(platform) {
                hidden.push(QuickRow::BezelOf(platform));
            }
            if platform.spec().native || !self.offers_scale(platform) {
                hidden.push(QuickRow::ScaleOf(platform));
            }
            if self.stretch_choices(platform).len() < 2 {
                hidden.push(QuickRow::StretchOf(platform));
            }
        }
        hidden
    }

    fn has_games(&self, platform: Platform) -> bool {
        self.shelves
            .iter()
            .any(|(rack, shelf)| *rack == Rack::Of(platform) && !shelf.carts.is_empty())
    }

    fn random_drawn(&self) -> bool {
        matches!(self.random_wallpaper, RandomDraw::Pick(_))
    }

    pub fn set_dev_tape(&mut self, face: TexId) {
        self.dev_tape = Some(face);
    }

    pub fn set_sticker_face(&mut self, face: TexId) {
        self.sticker_face = Some(face);
    }

    pub fn set_about_face(&mut self, face: TexId) {
        self.about_face = Some(face);
    }

    pub fn about_flipped(&self) -> bool {
        self.about_back
    }

    pub fn about_flip_progress(&self) -> f32 {
        self.about_flip
    }

    pub fn set_clock_faces(&mut self, line: TexId, hint: TexId) {
        self.clock_faces = Some((line, hint));
    }

    pub fn set_clock_back_face(&mut self, back: (TexId, u32)) {
        self.clock_back = Some(back);
    }

    pub fn set_star_face(&mut self, face: TexId, w: u32, h: u32) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_star(face, w, h);
        }
    }

    fn mark_stars(&mut self) {
        let state = &self.state;
        for (_, shelf) in &mut self.shelves {
            shelf.mark_starred(|c| state.is_favorite(c.platform, &c.stem));
        }
    }

    pub fn set_cart_shadow(&mut self, mould: Mould, face: TexId) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_shadow(mould, face);
        }
    }

    /// Moulds used by carts on the active shelf, for eager shadow upload at boot.
    pub fn active_moulds(&self) -> Vec<Mould> {
        let mut out = Vec::new();
        let Some((_, shelf)) = self.shelves.get(self.shelf_at) else {
            return out;
        };
        for p in shelf.carts.iter().map(|c| c.platform) {
            Self::push_platform_moulds(&mut out, p);
        }
        out
    }

    /// Moulds used by any shelf on the card, prioritized ahead of unused moulds during async boot.
    pub fn present_moulds(&self) -> Vec<Mould> {
        let mut out = Vec::new();
        for (rack, _) in &self.shelves {
            if let Rack::Of(p) = rack {
                Self::push_platform_moulds(&mut out, *p);
            }
        }
        out
    }

    fn push_platform_moulds(out: &mut Vec<Mould>, platform: Platform) {
        let moulds: &[Mould] = match platform {
            Platform::Gb | Platform::Gbc => &[Mould::Notched, Mould::Rounded],
            _ => &[Mould::of(platform)],
        };
        for &m in moulds {
            if !out.contains(&m) {
                out.push(m);
            }
        }
    }

    pub fn set_cart_backing(&mut self, mould: Mould, face: TexId) {
        for (_, shelf) in &mut self.shelves {
            shelf.set_backing(mould, face);
        }
    }

    pub fn set_ground(&mut self, face: TexId) {
        self.ground = Some(face);
    }

    pub fn set_blur(&mut self, face: TexId) {
        self.blur = Some(face);
    }

    pub fn set_wallpaper(&mut self, face: TexId) {
        self.wallpaper = Some(face);
    }

    /// Whether the clock reads 7:05 PM rather than 19:05.
    pub fn clock_12h(&self) -> bool {
        self.state.clock_12h
    }

    pub fn set_net_faces(&mut self, faces: [TexId; 3]) {
        self.net_faces = Some(faces);
    }

    /// The footer's icons for the networks that are up: Wi-Fi when it has joined one, Bluetooth
    /// when a device is connected, and a cast while the screen is going to a TV.
    pub fn net_icons(&self) -> Vec<TexId> {
        let Some([wifi, bt, cast]) = self.net_faces else {
            return Vec::new();
        };
        let mut icons = Vec::new();
        if self.wifi_view.connected.is_some() {
            icons.push(wifi);
        }
        if self.bt_view.devices.iter().any(|d| d.connected) {
            icons.push(bt);
        }
        if self.cast_view.casting.is_some() {
            icons.push(cast);
        }
        icons
    }

    pub fn set_bolt_face(&mut self, bolt: TexId) {
        self.bolt = Some(bolt);
    }

    pub fn set_hud_bolt_face(&mut self, bolt: TexId) {
        self.hud_bolt = Some(bolt);
    }

    pub fn set_slot_faces(&mut self, back: TexId, front: TexId) {
        self.slot_faces = Some((back, front));
    }

    pub fn set_shelf_platform_face(&mut self, face: TexId, w: u32) {
        self.shelf_platform = slot_ui::Printed::new(face, w);
    }

    pub fn clear_shelf_platform(&mut self) {
        self.shelf_platform = slot_ui::Printed::default();
    }

    pub fn slot_text(&self) -> Option<String> {
        if let Some(labels) = self.trophy_labels() {
            return Some(labels.detail);
        }
        match self.slot_letter {
            Some(letter) => Some(letter.to_string()),
            None => self.shelf_platform_name().map(str::to_string),
        }
    }

    /// The line above the shelf's system name, where a screen has a third.
    pub fn note_text(&self) -> Option<String> {
        self.trophy_labels().and_then(|labels| labels.note)
    }

    pub fn set_shelf_note_face(&mut self, face: TexId, w: u32) {
        self.shelf_note = slot_ui::Printed::new(face, w);
    }

    pub fn clear_shelf_note(&mut self) {
        self.shelf_note = slot_ui::Printed::default();
    }

    pub fn title_text(&self) -> Option<String> {
        if let Some(labels) = self.trophy_labels() {
            return Some(labels.title);
        }
        if !self.state.show_titles {
            return None;
        }
        let shelf = self.shelf();
        let cart = shelf.carts.get(shelf.index)?;
        let label = slot_ui::label_text(cart);
        let secs = self.playtime.game_secs(cart.platform, &cart.stem);
        if secs > 0 {
            Some(format!(
                "{label} · {}",
                crate::playtime::format_duration(secs)
            ))
        } else {
            Some(label)
        }
    }

    pub fn set_shelf_title_face(&mut self, face: TexId, w: u32) {
        self.shelf_title = slot_ui::Printed::new(face, w);
    }

    pub fn clear_shelf_title(&mut self) {
        self.shelf_title = slot_ui::Printed::default();
    }

    fn title_alpha(&self) -> f32 {
        if !self.state.show_titles
            || (matches!(self.slot_name, SlotName::Waiting) && self.slot_text().is_some())
        {
            return 0.0;
        }
        let named = match self.slot_name {
            SlotName::Named(at) => Some(self.now().saturating_sub(at)),
            _ => None,
        };
        if named.is_some_and(|t| t < SLOT_NAME_IN_MS + SLOT_NAME_HOLD_MS) {
            return 0.0;
        }
        1.0 - self.slot_name_alpha() / SLOT_NAME_ALPHA
    }

    pub fn shelf_platform_name(&self) -> Option<&'static str> {
        if !self.shelf_visible(self.shelf_at) {
            return None;
        }
        self.next_shelf(1)?;
        Some(self.shelves[self.shelf_at].0.name())
    }

    pub fn set_battery_percent_face(&mut self, face: TexId, w: u32) {
        self.battery_percent = slot_ui::Printed::new(face, w);
    }

    pub fn set_shelf_clock_face(&mut self, face: TexId, w: u32) {
        self.shelf_clock = slot_ui::Printed::new(face, w);
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn carts(&self) -> impl Iterator<Item = &Cart> {
        self.shelves
            .iter()
            .filter(|(r, _)| r.platform().is_some())
            .flat_map(|(_, shelf)| shelf.carts.iter())
    }

    pub fn seated_cart(&self) -> Option<&Cart> {
        let stem = match &self.phase {
            Phase::Inserting { cart, .. }
            | Phase::Playing { cart }
            | Phase::Ejecting { cart, .. }
            | Phase::Polaroids { cart } => cart,
            Phase::Doze { cart: Some(cart) } => cart,
            _ => return None,
        };
        self.shelf().carts.iter().find(|c| c.stem == *stem)
    }

    /// One game on the card; the ports and apps beside it are not games.
    pub fn single_cart(&self) -> bool {
        !self.kiosk.active
            && self
                .carts()
                .filter(|c| !matches!(c.platform, Platform::Ports | Platform::Apps))
                .count()
                == 1
    }

    pub fn set_faces(&mut self, faces: Vec<TexId>) {
        let mut faces = faces.into_iter();
        for (_, shelf) in &mut self.shelves {
            let n = shelf.carts.len();
            shelf.set_faces(faces.by_ref().take(n).collect());
        }
    }

    pub fn face_wants(&self) -> Vec<FaceWant> {
        let here = self.shelf();
        let screen = here.on_screen();
        let mut wants: Vec<(usize, usize)> = screen.iter().map(|i| (self.shelf_at, *i)).collect();
        for at in self.neighbour_shelves() {
            wants.extend(self.shelves[at].1.on_screen().into_iter().map(|i| (at, i)));
        }
        wants.extend(
            here.around(FACE_AHEAD)
                .into_iter()
                .filter(|i| !screen.contains(i))
                .map(|i| (self.shelf_at, i)),
        );
        let mut out: Vec<FaceWant> = wants
            .into_iter()
            .filter(|(at, i)| self.shelves[*at].1.face(*i).is_none())
            .map(|(shelf, index)| FaceWant {
                shelf,
                index,
                on_screen: shelf == self.shelf_at && screen.contains(&index),
            })
            .collect();
        // The carousel's carts are wanted as soon as the room is opened, so its carts do not
        // come up as blanks.
        if self.on_trophy_carousel() {
            let shown = self.trophy_shelf.on_screen();
            out.extend(
                shown
                    .iter()
                    .chain(
                        self.trophy_shelf
                            .around(FACE_AHEAD)
                            .iter()
                            .filter(|i| !shown.contains(i)),
                    )
                    .filter(|i| self.trophy_shelf.face(**i).is_none())
                    .map(|i| FaceWant {
                        shelf: TROPHY_SHELF,
                        index: *i,
                        on_screen: shown.contains(i),
                    }),
            );
        }
        out
    }

    pub fn face_cart(&self, shelf: usize, index: usize) -> Option<&Cart> {
        match shelf {
            TROPHY_SHELF => self.trophy_shelf.carts.get(index),
            _ => self.shelves.get(shelf)?.1.carts.get(index),
        }
    }

    pub fn set_cart_face(&mut self, shelf: usize, index: usize, tex: TexId) -> Option<TexId> {
        match shelf {
            TROPHY_SHELF => self.trophy_shelf.set_face(index, tex),
            _ => self.shelves.get_mut(shelf)?.1.set_face(index, tex),
        }
    }

    pub fn set_cart_interior(&mut self, shelf: usize, index: usize, tex: TexId) -> Option<TexId> {
        match shelf {
            TROPHY_SHELF => self.trophy_shelf.set_interior(index, tex),
            _ => self.shelves.get_mut(shelf)?.1.set_interior(index, tex),
        }
    }

    /// The carts whose faces want building again, now they have a label.
    pub fn take_relabelled(&mut self) -> Vec<(usize, usize)> {
        std::mem::take(&mut self.relabelled)
    }

    /// Takes every label off the card and off the shelves, for the art to be found afresh.
    fn clear_art(&mut self) -> usize {
        let Some(root) = self.root.clone() else {
            return 0;
        };
        let gone = crate::scrape::clear(&root);
        if let Some(scraper) = &self.scraper {
            scraper.forget();
        }
        self.scrape_view = ScrapeView::default();
        self.labelled = 0;
        for (at, (_, shelf)) in self.shelves.iter_mut().enumerate() {
            for i in 0..shelf.carts.len() {
                if shelf.carts[i].label.is_none() {
                    continue;
                }
                shelf.unlabel(i);
                if shelf.face(i).is_some() {
                    self.relabelled.push((at, i));
                }
            }
        }
        gone
    }

    /// Puts each label the scraper has made since last time on its cart, on every shelf the
    /// game is on, so it shows without slot starting again.
    fn show_scraped(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let made = self
            .scrape_view
            .made
            .get(self.labelled..)
            .unwrap_or_default();
        for (platform, stem) in made {
            let label = root
                .join("Labels")
                .join(platform.dir_name())
                .join(format!("{stem}.png"));
            for (at, (_, shelf)) in self.shelves.iter_mut().enumerate() {
                for i in 0..shelf.carts.len() {
                    let cart = &shelf.carts[i];
                    if cart.platform != *platform || cart.stem != *stem {
                        continue;
                    }
                    shelf.relabel(i, label.clone());
                    // A cart with no face yet gets one with the label when it comes into view.
                    if shelf.face(i).is_some() {
                        self.relabelled.push((at, i));
                    }
                }
            }
        }
        self.labelled = self.scrape_view.made.len();
    }

    pub fn shed_faces(&mut self) -> Vec<TexId> {
        let neighbours = self.neighbour_shelves();
        let mut shed = std::mem::take(&mut self.orphaned);
        for (at, (_, shelf)) in self.shelves.iter_mut().enumerate() {
            let keep = if at == self.shelf_at {
                shelf.around(FACE_KEEP)
            } else if neighbours.contains(&at) {
                shelf.on_screen()
            } else {
                Vec::new()
            };
            for i in 0..shelf.carts.len() {
                if !keep.contains(&i) {
                    shed.extend(shelf.take_face(i));
                    shed.extend(shelf.take_interior(i));
                }
            }
        }
        // The carousel keeps what it shows while it is on screen, and nothing once it is not.
        let keep = match self.on_trophy_carousel() {
            true => self.trophy_shelf.around(FACE_KEEP),
            false => Vec::new(),
        };
        for i in 0..self.trophy_shelf.carts.len() {
            if !keep.contains(&i) {
                shed.extend(self.trophy_shelf.take_face(i));
                shed.extend(self.trophy_shelf.take_interior(i));
            }
        }
        shed
    }

    fn neighbour_shelves(&self) -> Vec<usize> {
        let mut out = Vec::new();
        for by in [1, -1] {
            if let Some(at) = self.next_shelf(by) {
                if !out.contains(&at) {
                    out.push(at);
                }
            }
        }
        out
    }

    pub fn set_snapshot(&mut self, snapshot: Box<dyn Snapshot>) {
        self.snapshot = Some(snapshot);
    }

    pub fn set_core(&mut self, core: Core) {
        self.core = core;
    }

    pub fn set_platform(&mut self, platform: Platform) {
        self.platform = platform;
    }

    pub fn set_left_stick(&mut self, present: bool) {
        self.left_stick = present;
    }

    /// Whether the left stick presses the d-pad now.
    pub fn left_stick_dpad(&self) -> bool {
        self.left_stick && self.state.left_stick_dpad
    }

    pub fn set_named_core(&mut self, named: bool) {
        self.named_core = named;
    }

    pub fn set_video_mode(&mut self, mode: VideoMode) {
        self.video_mode = mode;
    }

    pub fn video_mode(&self) -> VideoMode {
        self.video_mode
    }

    pub fn source_rect(&self) -> [f32; 4] {
        if self.overlay_shown() {
            // The bezel's window is the screen's shape, so it takes the picture alone.
            let [x0, y0, x1, y1] = self.picture_rect();
            return [x0, y0, x1 - x0, y1 - y0];
        }
        self.picture().1
    }

    pub fn picture(&self) -> (Sizing, [f32; 4]) {
        self.picture_of(self.playing_platform(), self.video_mode)
    }

    fn picture_of(&self, platform: Platform, mode: VideoMode) -> (Sizing, [f32; 4]) {
        video_mode::picture_for(
            platform,
            mode,
            self.resolved_scale(platform),
            self.resolved_stretch(platform),
        )
    }

    pub fn game_layout(&self) -> GameLayout {
        if self.game_menu.is_some() {
            return GameLayout::BAND;
        }
        self.game_layout_of_mode(self.playing_platform(), self.video_mode)
    }

    pub fn game_layout_of(&self, platform: Platform) -> GameLayout {
        self.game_layout_of_mode(platform, VideoMode::Actual)
    }

    fn game_layout_of_mode(&self, platform: Platform, mode: VideoMode) -> GameLayout {
        if self.fills_panel(platform) {
            return GameLayout {
                panel: true,
                ..GameLayout::BAND
            };
        }
        if platform.spec().native {
            return GameLayout::BAND;
        }
        let sizing = self.picture_of(platform, mode).0;
        slot_gfx::game_layout(self.panel, platform.picture(), sizing)
    }

    /// Whether a system drawn at its own shape is stretched over the whole screen instead.
    fn fills_screen(&self, platform: Platform) -> bool {
        platform.spec().native && self.resolved_stretch(platform) == Stretch::FullScreen
    }

    /// Whether the game is drawn over the whole screen: stretched, or the DS, whose two screens
    /// stacked are as large as the screen lets them be at their own shape.
    fn fills_panel(&self, platform: Platform) -> bool {
        self.fills_screen(platform) || platform == Platform::Nds
    }

    /// Whether the playing game's picture is stretched past its own shape, so its aspect is not
    /// kept: stretched in the band, or over the whole screen.
    pub fn picture_stretched(&self) -> bool {
        self.video_mode == VideoMode::Stretch || self.fills_screen(self.playing_platform())
    }

    pub fn picture_fills(&self) -> bool {
        self.video_mode == VideoMode::Stretch
            || self.picture().0 == Sizing::Panel
            || self.fills_panel(self.playing_platform())
    }

    fn shown_as(
        &self,
        platform: Platform,
        mode: VideoMode,
        scale: Scale,
        stretch: Stretch,
    ) -> (bool, [i32; 4]) {
        let (sizing, source) = video_mode::picture_for(platform, mode, scale, stretch);
        let layout = slot_gfx::game_layout(self.panel, platform.picture(), sizing);
        let (w, h) = platform.picture();
        let (sw, sh) = (slot_gfx::SRC_W as f32, slot_gfx::SRC_H as f32);
        let crop = [
            (sw - w as f32) / 2.0 / sw,
            (sh - h as f32) / 2.0 / sh,
            w as f32 / sw,
            h as f32 / sh,
        ];
        let [rx, ry, rw, rh] = layout.rect;
        let at = |from: f32, len: f32, off: f32, src: f32, size: f32| {
            ((from + (off - src) / len * size) * 100.0).round() as i32
        };
        (
            layout.panel,
            [
                at(rx, source[2], crop[0], source[0], rw),
                at(ry, source[3], crop[1], source[1], rh),
                (crop[2] / source[2] * rw * 100.0).round() as i32,
                (crop[3] / source[3] * rh * 100.0).round() as i32,
            ],
        )
    }

    fn scale_candidates(platform: Platform) -> &'static [Scale] {
        if platform.spec().native {
            return &[];
        }
        match platform {
            Platform::Gba => &[Scale::Fit, Scale::Integer, Scale::FullScreen],
            _ => &[Scale::SpFrame, Scale::Integer, Scale::Fit],
        }
    }

    fn state_scale(&self, platform: Platform) -> Scale {
        match platform {
            Platform::Gba => self.state.scale_gba,
            Platform::Gbc => self.state.scale_gbc,
            _ => self.state.scale_gb,
        }
    }

    fn state_scale_mut(&mut self, platform: Platform) -> &mut Scale {
        match platform {
            Platform::Gba => &mut self.state.scale_gba,
            Platform::Gbc => &mut self.state.scale_gbc,
            _ => &mut self.state.scale_gb,
        }
    }

    fn state_stretch(&self, platform: Platform) -> Stretch {
        self.state.stretches[platform.index()]
    }

    fn state_stretch_mut(&mut self, platform: Platform) -> &mut Stretch {
        &mut self.state.stretches[platform.index()]
    }

    /// Whether the Scale row would change anything: there are two ways to draw the game, and no
    /// overlay bezel places it in a window of its own, as one with no `_fit`/`_integer` name does.
    fn offers_scale(&self, platform: Platform) -> bool {
        let overlay_places = matches!(
            self.resolved_bezel(platform),
            BezelPick::File(name) if slot_store::bezel_scale(&name).is_none()
        );
        !overlay_places && self.scale_choices(platform).len() >= 2
    }

    pub fn scale_choices(&self, platform: Platform) -> Vec<Scale> {
        let mut seen = Vec::new();
        let mut choices = Vec::new();
        for &scale in Self::scale_candidates(platform) {
            let shown = self.shown_as(platform, VideoMode::Actual, scale, Stretch::Classic);
            match seen.iter().position(|s| *s == shown) {
                Some(at) if choices[at] == Scale::SpFrame => choices[at] = scale,
                Some(_) => {}
                None => {
                    seen.push(shown);
                    choices.push(scale);
                }
            }
        }
        choices
    }

    pub fn stretch_choices(&self, platform: Platform) -> Vec<Stretch> {
        if platform == Platform::Gba {
            return Vec::new();
        }
        // A system drawn at its own shape keeps it, or fills the whole screen.
        if platform.spec().native {
            return vec![Stretch::Classic, Stretch::FullScreen];
        }
        let scale = self.resolved_scale(platform);
        let mut seen = Vec::new();
        let mut choices = Vec::new();
        for stretch in [Stretch::Classic, Stretch::FullScreen] {
            let shown = self.shown_as(platform, VideoMode::Stretch, scale, stretch);
            if !seen.contains(&shown) {
                seen.push(shown);
                choices.push(stretch);
            }
        }
        choices
    }

    pub fn resolved_scale(&self, platform: Platform) -> Scale {
        let pick = match (platform, self.state_scale(platform)) {
            // GBA offers no SP Screen of its own: the default is its band, which is Fit.
            (Platform::Gba, Scale::SpFrame) => Scale::Fit,
            (_, pick) => pick,
        };
        let choices = self.scale_choices(platform);
        if choices.contains(&pick) {
            return pick;
        }
        if pick == Scale::SpFrame && choices.contains(&Scale::Integer) {
            return Scale::Integer;
        }
        choices.first().copied().unwrap_or(pick)
    }

    pub fn drawn_scale(&self, platform: Platform) -> Scale {
        self.resolved_scale(platform)
    }

    pub fn resolved_stretch(&self, platform: Platform) -> Stretch {
        let pick = self.state_stretch(platform);
        let choices = self.stretch_choices(platform);
        if choices.contains(&pick) {
            pick
        } else {
            choices.first().copied().unwrap_or(pick)
        }
    }

    fn cycle_scale(&mut self, platform: Platform, right: bool) {
        let choices = self.scale_choices(platform);
        if choices.is_empty() {
            return;
        }
        let current = self.resolved_scale(platform);
        let at = choices.iter().position(|s| *s == current).unwrap_or(0);
        let n = choices.len();
        *self.state_scale_mut(platform) = choices[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }];
    }

    fn cycle_stretch(&mut self, platform: Platform, right: bool) {
        let choices = self.stretch_choices(platform);
        if choices.is_empty() {
            return;
        }
        let current = self.resolved_stretch(platform);
        let at = choices.iter().position(|s| *s == current).unwrap_or(0);
        let n = choices.len();
        *self.state_stretch_mut(platform) = choices[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }];
    }

    fn slot_owns_the_shoulders(&self) -> bool {
        matches!(self.phase, Phase::Playing { .. }) && !self.platform.spec().shoulders
    }

    pub fn taken_buttons(&self) -> &'static [Btn] {
        if self.slot_owns_the_shoulders() {
            &[Btn::L1, Btn::R1]
        } else {
            &[]
        }
    }

    pub fn takes_from_the_game(&self, action: Action) -> bool {
        match action {
            Action::GbaDown(btn) | Action::GbaUp(btn) => self.taken_buttons().contains(&btn),
            _ => false,
        }
    }

    fn set_picture(&mut self, mode: VideoMode) {
        if self.video_mode == mode {
            return;
        }
        self.video_mode = mode;
        let (Some(root), Phase::Playing { cart }) = (self.root.clone(), &self.phase) else {
            return;
        };
        let written = video_mode::write_video_mode(&root, cart, mode);
        if let Err(e) = &written {
            eprintln!("slot: video: could not write video_mode.txt: {e}");
        }
        self.card_writes.wrote("video_mode.txt", &written);
    }

    pub fn set_link_loaded(&mut self, serial: &'static str) {
        self.link_loaded = Some(serial);
    }

    pub fn link_mode(&self, stem: &str) -> (LinkKind, &'static str) {
        let Some((cart, auto)) = self.auto_link(stem) else {
            return (LinkKind::Cable, "auto");
        };
        let chosen = self.link_choices.get(stem).copied().unwrap_or(auto);
        (chosen, serial_option(chosen, auto, &cart.code, &cart.title))
    }

    pub fn link_active(&self) -> bool {
        self.link.is_some()
    }

    pub fn begin_link(&mut self, client_id: u16) {
        self.link = Some(LinkSession {
            client_id,
            lost_at: None,
        });
        self.sync_link_badge();
    }

    pub fn link_client_id(&self) -> Option<u16> {
        self.link.as_ref().map(|s| s.client_id)
    }

    pub fn may_rewind(&self) -> bool {
        self.records_rewind() && !self.link_active()
    }

    /// Whether the game in the slot earns hardcore achievements, which no rewind or loaded state
    /// may touch. Turning Hardcore on waits for the next game; turning it off counts at once.
    pub fn hardcore(&self) -> bool {
        self.hardcore_game == HardcoreGame::On
    }

    pub fn set_hardcore_game(&mut self, on: bool) {
        self.hardcore_game = if on {
            HardcoreGame::On
        } else {
            HardcoreGame::Off
        };
    }

    /// Whether Hardcore was turned off during the game since last asked.
    pub fn take_softcore(&mut self) -> bool {
        let dropped = self.hardcore_game == HardcoreGame::Dropped;
        if dropped {
            self.hardcore_game = HardcoreGame::Off;
        }
        dropped
    }

    /// Whether the next game started would earn hardcore achievements.
    pub fn wants_hardcore(&self) -> bool {
        self.state.hardcore
    }

    pub fn turbo(&self) -> bool {
        self.state.turbo && self.platform.spec().turbo
    }

    pub fn records_rewind(&self) -> bool {
        self.state.rewind && self.platform.spec().rewind && !self.hardcore()
    }

    /// Whether Select + X goes to the game: DraStic's and PPSSPP's shims open the emulator's own menu
    /// on it. Not in kiosk mode, whose games keep to themselves.
    pub fn game_menu_chord(&self) -> bool {
        matches!(self.phase, Phase::Playing { .. })
            && self.in_game_menu.is_none()
            && !self.kiosk.active
            && matches!(self.platform, Platform::Nds | Platform::Psp)
    }

    /// Whether L2 and R2 belong to the game, not to rewind and fast forward.
    pub fn game_triggers(&self) -> bool {
        matches!(self.phase, Phase::Playing { .. })
            && self.in_game_menu.is_none()
            && self.platform.spec().triggers
    }

    pub fn picture_rect(&self) -> [f32; 4] {
        let (w, h) = self.platform.picture();
        let (sw, sh) = (slot_gfx::SRC_W as f32, slot_gfx::SRC_H as f32);
        let (x, y) = ((sw - w as f32) / 2.0, (sh - h as f32) / 2.0);
        [x / sw, y / sh, (x + w as f32) / sw, (y + h as f32) / sh]
    }

    pub fn may_load_state(&self) -> bool {
        !self.link_active() && !self.hardcore()
    }

    /// Whether play may pause for a menu now. Hardcore, as in RetroArch, wants some play between
    /// pauses, so that pausing cannot step through the game a few frames at a time.
    fn may_pause(&mut self) -> bool {
        if !self.hardcore() {
            return true;
        }
        let wait = self.snapshot.as_ref().map_or(0, |s| s.pause_wait());
        if wait == 0 {
            return true;
        }
        let secs = wait.div_ceil(60);
        let s = if secs == 1 { "" } else { "s" };
        self.cheevo_line(format!(
            "Hardcore: play {secs} more second{s} before pausing"
        ));
        false
    }

    pub fn may_fast_forward(&self) -> bool {
        self.state.ff_speed != 0 && !self.link_active()
    }

    pub fn end_link(&mut self) {
        self.link = None;
        self.link_player = None;
        self.sync_link_badge();
        self.radio.ask(RadioJob::Down);
        self.cool_radio();
    }

    pub fn peer_lost(&mut self) {
        if matches!(self.game_menu, Some(GameMenu::Linked { .. })) {
            self.game_menu = None;
        }
        let now = self.now();
        if let Some(session) = &mut self.link {
            session.lost_at.get_or_insert(now);
        }
        self.sync_link_badge();
    }

    /// Clears a transient link-loss countdown once the peer answers again, restoring the healthy
    /// badge before `LINK_LOST_MS` tears the session down.
    pub fn peer_back(&mut self) {
        let cleared = self
            .link
            .as_mut()
            .is_some_and(|session| session.lost_at.take().is_some());
        if cleared {
            self.sync_link_badge();
        }
    }

    pub fn bios_mismatch(&mut self) {
        if !self.link_active() {
            return;
        }
        let role = self
            .link_client_id()
            .map_or(self.last_role, LinkRow::from_client_id);
        self.end_link();
        self.hud.toast(Toast::BiosMismatch, self.now());
        self.unplug(role);
    }

    /// How a session over the link runs the two machines for this game, this end being the one
    /// `client_id` names. Whether the game may link at all is settled when the menu opens; this
    /// is the shape the session itself takes, for the emu thread to run.
    pub fn link_play(&self, client_id: u16) -> LinkPlay {
        match (self.link_player, self.platform) {
            // mGBA runs both machines itself, and the joiner is the pair's second machine.
            (Some(player), _) => LinkPlay::Paired { player },
            // A Game Boy Advance core links the two consoles itself, over its own wire protocol.
            (None, Platform::Gba) => LinkPlay::CoreLink,
            // Every other system plays as two copies of one core: the host is player 1, on
            // port 0, and the joiner player 2, on port 1.
            (None, _) => LinkPlay::Lockstep {
                player: u8::from(client_id != 0),
            },
        }
    }

    /// The other device runs something this one cannot play with, or the two games would not
    /// stay together: the session ends and the screen says why.
    pub fn netplay_refused(&mut self, fail: Reject) {
        if !self.link_active() {
            return;
        }
        let role = self
            .link_client_id()
            .map_or(self.last_role, LinkRow::from_client_id);
        self.end_link();
        self.hud.toast(refusal_toast(fail), self.now());
        self.unplug(role);
    }

    pub fn peer_ended(&mut self) {
        if !self.link_active() {
            return;
        }
        let role = self
            .link_client_id()
            .map_or(self.last_role, LinkRow::from_client_id);
        self.end_link();
        self.hud.toast(Toast::PeerEnded, self.now());
        self.unplug(role);
    }

    pub fn link_badge(&self) -> LinkBadge {
        self.hud.link()
    }

    /// Which way this game's link is drawn: a link cable, or the wireless adapter.
    pub fn link_hardware(&self) -> LinkKind {
        self.link_hardware
    }

    pub fn set_link_badge_faces(&mut self, faces: Vec<TexId>) {
        self.hud.set_link_faces(faces);
    }

    fn sync_link_badge(&mut self) {
        let badge = match &self.link {
            None => LinkBadge::Off,
            Some(s) => match (s.client_id == 0, s.lost_at.is_some()) {
                (true, false) => LinkBadge::Hosting,
                (false, false) => LinkBadge::Joined,
                (true, true) => LinkBadge::HostingLost,
                (false, true) => LinkBadge::JoinedLost,
            },
        };
        self.hud.set_link(badge);
    }

    pub fn take_sfx(&mut self) -> Option<Sfx> {
        self.sfx.take()
    }

    fn stick_led_config(&self) -> slot_power::StickLedConfig {
        let effect = match self.state.stick_led {
            slot_store::StickLedMode::Off => slot_power::StickLedEffect::Off,
            slot_store::StickLedMode::Rainbow => slot_power::StickLedEffect::Rainbow,
            slot_store::StickLedMode::Cycle => slot_power::StickLedEffect::Cycle,
            slot_store::StickLedMode::Solid => slot_power::StickLedEffect::Solid,
            slot_store::StickLedMode::Breath => slot_power::StickLedEffect::Breath,
            slot_store::StickLedMode::Pulse => slot_power::StickLedEffect::Pulse,
            slot_store::StickLedMode::Reactive => slot_power::StickLedEffect::Reactive,
            slot_store::StickLedMode::CustomCycle => slot_power::StickLedEffect::Solid,
        };
        let base = if self.state.stick_led == slot_store::StickLedMode::CustomCycle {
            self.state
                .stick_led_sequence
                .first()
                .copied()
                .unwrap_or_else(|| self.state.stick_led_color.rgb())
        } else {
            self.state.stick_led_color.rgb()
        };
        let rgb = if self.state.stick_led == slot_store::StickLedMode::Reactive {
            dim_rgb(base, 0.6)
        } else {
            base
        };
        slot_power::StickLedConfig {
            effect,
            rgb,
            rgb_right: None,
            rings: None,
        }
    }

    /// Updates reactive directional-wave stick LEDs from live analog axes (`[lx, ly, rx, ry]`),
    /// smoothed and rate-limited (<= 12.5 Hz with a channel deadband) so serial/sysfs is never spammed.
    pub fn update_reactive_stick_led(&mut self, sticks: [i16; 4]) {
        if self.state.stick_led != slot_store::StickLedMode::Reactive {
            return;
        }
        if !self.power.as_ref().is_some_and(Power::has_stick_led_color) {
            return;
        }
        let now = self.now();
        let rest = dim_rgb(self.state.stick_led_color.rgb(), 0.55);
        if let Some((left, right, peak_l, peak_r)) = self.reactive_led.step(sticks, rest, now) {
            if let Some(power) = &mut self.power {
                power.set_stick_led(slot_power::StickLedConfig {
                    effect: slot_power::StickLedEffect::Reactive,
                    rgb: peak_l,
                    rgb_right: Some(peak_r),
                    rings: Some((left, right)),
                });
            }
        }
    }

    /// Previews a single solid RGB color on the hardware stick LEDs immediately.
    fn preview_stick_led_rgb(&mut self, rgb: [u8; 3]) {
        if let Some(power) = &mut self.power {
            power.set_stick_led(slot_power::StickLedConfig {
                effect: slot_power::StickLedEffect::Solid,
                rgb,
                rgb_right: None,
                rings: None,
            });
        }
    }

    /// Smoothly crossfades through `state.stick_led_sequence` when `CustomCycle` is active,
    /// rate-limited to <= 10 Hz with a channel deadband so serial is never spammed.
    fn tend_stick_led_cycle(&mut self) {
        if self.state.stick_led != slot_store::StickLedMode::CustomCycle {
            return;
        }
        if matches!(self.phase, Phase::StickLed(_) | Phase::Doze { .. }) {
            return;
        }
        if !self.power.as_ref().is_some_and(Power::has_stick_led_color) {
            return;
        }
        let n = self.state.stick_led_sequence.len();
        if n < 2 {
            return;
        }
        let now = self.now();
        if now.saturating_sub(self.custom_cycle_ms) < 100 {
            return;
        }
        const STOP_MS: u64 = 3500;
        let total = STOP_MS * n as u64;
        let pos = now % total;
        let idx = (pos / STOP_MS) as usize;
        let next = (idx + 1) % n;
        let t = (pos % STOP_MS) as f32 / STOP_MS as f32;
        let a = self.state.stick_led_sequence[idx];
        let b = self.state.stick_led_sequence[next];
        let col = [
            (f32::from(a[0]) + (f32::from(b[0]) - f32::from(a[0])) * t).round() as u8,
            (f32::from(a[1]) + (f32::from(b[1]) - f32::from(a[1])) * t).round() as u8,
            (f32::from(a[2]) + (f32::from(b[2]) - f32::from(a[2])) * t).round() as u8,
        ];
        if let Some(prev) = self.custom_cycle_sent {
            if !(0..3).any(|i| (i16::from(col[i]) - i16::from(prev[i])).abs() >= 6) {
                return;
            }
        }
        self.custom_cycle_ms = now;
        self.custom_cycle_sent = Some(col);
        self.preview_stick_led_rgb(col);
    }

    fn stick_led_page(&self, edit: &StickLedEdit) -> slot_ui::StickLedPage {
        match edit {
            StickLedEdit::ColorPicker {
                hue,
                sat,
                val,
                cursor,
                stop,
                ..
            } => slot_ui::StickLedPage {
                back: Some(
                    if stop.is_some() {
                        "Sequence"
                    } else {
                        "General"
                    }
                    .into(),
                ),
                screen: slot_ui::StickLedScreen::Picker {
                    heading: match stop {
                        Some(i) => format!("Stop {} Color", i + 1),
                        None => "Stick LED Color".into(),
                    },
                    hue: *hue,
                    sat: *sat,
                    val: *val,
                    cursor: *cursor,
                },
                legends: vec![
                    Legend::new(ButtonLegend::A, "Save"),
                    Legend::new(ButtonLegend::B, "Cancel"),
                ],
            },
            StickLedEdit::Sequence { cursor } => slot_ui::StickLedPage {
                back: Some("General".into()),
                screen: slot_ui::StickLedScreen::Sequence {
                    stops: self.state.stick_led_sequence.clone(),
                    cursor: *cursor,
                },
                legends: vec![
                    Legend::new(ButtonLegend::A, "Edit"),
                    Legend::new(ButtonLegend::X, "Remove"),
                    Legend::new(ButtonLegend::B, "Done"),
                ],
            },
        }
    }

    fn stick_led_input(&mut self, edit: StickLedEdit, action: Action) {
        let Action::GbaDown(btn) = action else {
            return;
        };
        match edit {
            StickLedEdit::ColorPicker {
                mut hue,
                mut sat,
                mut val,
                mut cursor,
                stop,
                original,
            } => match btn {
                Btn::Up => {
                    cursor = (cursor + 2) % 3;
                    self.phase = Phase::StickLed(StickLedEdit::ColorPicker {
                        hue,
                        sat,
                        val,
                        cursor,
                        stop,
                        original,
                    });
                }
                Btn::Down => {
                    cursor = (cursor + 1) % 3;
                    self.phase = Phase::StickLed(StickLedEdit::ColorPicker {
                        hue,
                        sat,
                        val,
                        cursor,
                        stop,
                        original,
                    });
                }
                Btn::Left | Btn::Right | Btn::L1 | Btn::R1 => {
                    let right = matches!(btn, Btn::Right | Btn::R1);
                    let fast = matches!(btn, Btn::L1 | Btn::R1);
                    match cursor {
                        0 => {
                            let step: u16 = if fast { 30 } else { 6 };
                            hue = if right {
                                (hue + step) % 360
                            } else {
                                (hue + 360 - step) % 360
                            };
                        }
                        1 => {
                            let step: u8 = if fast { 20 } else { 5 };
                            sat = if right {
                                sat.saturating_add(step).min(100)
                            } else {
                                sat.saturating_sub(step)
                            };
                        }
                        _ => {
                            let step: u8 = if fast { 20 } else { 5 };
                            val = if right {
                                val.saturating_add(step).min(100)
                            } else {
                                val.saturating_sub(step).max(10)
                            };
                        }
                    }
                    let rgb = slot_ui::stick_led::hsv_u8(hue, sat, val);
                    self.preview_stick_led_rgb(rgb);
                    self.phase = Phase::StickLed(StickLedEdit::ColorPicker {
                        hue,
                        sat,
                        val,
                        cursor,
                        stop,
                        original,
                    });
                }
                Btn::A => {
                    let rgb = slot_ui::stick_led::hsv_u8(hue, sat, val);
                    match stop {
                        Some(i) => {
                            if let Some(slot) = self.state.stick_led_sequence.get_mut(i) {
                                *slot = rgb;
                            }
                            self.persist();
                            self.phase = Phase::StickLed(StickLedEdit::Sequence { cursor: i });
                            self.preview_stick_led_rgb(rgb);
                        }
                        None => {
                            self.state.stick_led_color = slot_store::StickLedColor::Custom(rgb);
                            let rest = dim_rgb(rgb, 0.55);
                            self.reactive_led.reset(rest);
                            let cfg = self.stick_led_config();
                            if let Some(power) = &mut self.power {
                                power.set_stick_led(cfg);
                            }
                            self.persist();
                            self.phase = Phase::QuickMenu {
                                row: QuickRow::StickLedColor,
                            };
                        }
                    }
                }
                Btn::B => match stop {
                    Some(i) => {
                        if let Some(slot) = self.state.stick_led_sequence.get_mut(i) {
                            *slot = original;
                        }
                        self.phase = Phase::StickLed(StickLedEdit::Sequence { cursor: i });
                        self.preview_stick_led_rgb(original);
                    }
                    None => {
                        let cfg = self.stick_led_config();
                        if let Some(power) = &mut self.power {
                            power.set_stick_led(cfg);
                        }
                        self.phase = Phase::QuickMenu {
                            row: QuickRow::StickLedColor,
                        };
                    }
                },
                _ => {}
            },
            StickLedEdit::Sequence { mut cursor } => {
                let len = self.state.stick_led_sequence.len();
                let can_add = len < 8;
                let total = len + usize::from(can_add);
                match btn {
                    Btn::Up if total > 0 => {
                        cursor = (cursor + total - 1) % total;
                        self.phase = Phase::StickLed(StickLedEdit::Sequence { cursor });
                        if let Some(&rgb) = self.state.stick_led_sequence.get(cursor) {
                            self.preview_stick_led_rgb(rgb);
                        }
                    }
                    Btn::Down if total > 0 => {
                        cursor = (cursor + 1) % total;
                        self.phase = Phase::StickLed(StickLedEdit::Sequence { cursor });
                        if let Some(&rgb) = self.state.stick_led_sequence.get(cursor) {
                            self.preview_stick_led_rgb(rgb);
                        }
                    }
                    Btn::A => {
                        if cursor < len {
                            let rgb = self.state.stick_led_sequence[cursor];
                            let (hue, sat, val) = slot_ui::stick_led::rgb_to_hsv(rgb);
                            self.phase = Phase::StickLed(StickLedEdit::ColorPicker {
                                hue,
                                sat,
                                val: val.max(10),
                                cursor: 0,
                                stop: Some(cursor),
                                original: rgb,
                            });
                            self.preview_stick_led_rgb(rgb);
                        } else if can_add {
                            let new_hue = ((len as u16) * 55) % 360;
                            let rgb = slot_ui::stick_led::hsv_u8(new_hue, 95, 100);
                            self.state.stick_led_sequence.push(rgb);
                            let idx = self.state.stick_led_sequence.len() - 1;
                            self.persist();
                            self.phase = Phase::StickLed(StickLedEdit::ColorPicker {
                                hue: new_hue,
                                sat: 95,
                                val: 100,
                                cursor: 0,
                                stop: Some(idx),
                                original: rgb,
                            });
                            self.preview_stick_led_rgb(rgb);
                        }
                    }
                    Btn::X if cursor < len && len > 2 => {
                        self.state.stick_led_sequence.remove(cursor);
                        let new_len = self.state.stick_led_sequence.len();
                        cursor = cursor.min(new_len.saturating_sub(1));
                        self.persist();
                        self.phase = Phase::StickLed(StickLedEdit::Sequence { cursor });
                        if let Some(&rgb) = self.state.stick_led_sequence.get(cursor) {
                            self.preview_stick_led_rgb(rgb);
                        }
                    }
                    Btn::L1 if cursor > 0 && cursor < len => {
                        self.state.stick_led_sequence.swap(cursor, cursor - 1);
                        cursor -= 1;
                        self.persist();
                        self.phase = Phase::StickLed(StickLedEdit::Sequence { cursor });
                    }
                    Btn::R1 if cursor + 1 < len => {
                        self.state.stick_led_sequence.swap(cursor, cursor + 1);
                        cursor += 1;
                        self.persist();
                        self.phase = Phase::StickLed(StickLedEdit::Sequence { cursor });
                    }
                    Btn::B => {
                        self.custom_cycle_sent = None;
                        self.custom_cycle_ms = 0;
                        let cfg = self.stick_led_config();
                        if let Some(power) = &mut self.power {
                            power.set_stick_led(cfg);
                        }
                        self.phase = Phase::QuickMenu {
                            row: QuickRow::StickLedSequence,
                        };
                    }
                    _ => {}
                }
            }
        }
    }

    pub fn set_power(&mut self, mut power: Power) {
        power.set_backlight(self.state.brightness);
        let rest = dim_rgb(self.state.stick_led_color.rgb(), 0.6);
        self.reactive_led.reset(rest);
        power.set_stick_led(self.stick_led_config());
        self.headphones = power.headphones();
        self.hud.set_headphones(self.headphones);
        self.restore_clock(&mut power);
        let secs = power.now();
        if matches!(self.phase, Phase::SetClock { .. }) || secs < clock::CLOCK_FLOOR {
            self.phase = clock_screen(secs, 0, false);
        }
        self.copy_card_log(&power);
        self.power = Some(power);
        self.battery_at = self.now();
        self.charge_at = self.now();
        self.last_led = None;
    }

    /// Puts the clock back to the last time the card was sure of when the kernel came up without
    /// one, as it does after a battery has been flat. The time put back is behind by however long
    /// the handheld lay dead, so it is corrected from the network once the Wi-Fi is up.
    fn restore_clock(&mut self, power: &mut Power) {
        let Some(root) = self.root.as_deref() else {
            return;
        };
        let Some(secs) = self.clock_keep.restore(root, power) else {
            return;
        };
        eprintln!("slot: clock: put back to {secs}, the last time the card knew");
    }

    /// Where a correction may come from. Tests hand this a time rather than reach the network.
    pub fn set_net_time(&mut self, source: Box<dyn clock::NetTime>) {
        self.clock_keep.set_net_time(source);
    }

    fn copy_card_log(&self, power: &Power) {
        let (Some(log), Some(root)) = (power.card_log(), &self.root) else {
            return;
        };
        if let Err(e) = crate::card_log::copy_to_card(&log, root) {
            eprintln!("slot: card log: {e}");
        }
    }

    fn log_card(&self, alarm: bool) {
        let Some(power) = &self.power else {
            return;
        };
        let Some(log) = power.card_log() else {
            return;
        };
        let kernel = if alarm {
            power.kernel_lines()
        } else {
            Vec::new()
        };
        let write_error = self.card_writes.last_error();
        let entry = crate::card_log::entry(&crate::card_log::CardEvent {
            secs: power.now(),
            alarm,
            read_only: self.card_read_only,
            write_error: write_error.as_deref(),
            cart: self.seated(),
            kernel: &kernel,
        });
        if let Err(e) = crate::card_log::append(&log, &entry) {
            eprintln!("slot: card log: {e}");
        }
    }

    pub fn set_rumble(&mut self, strength: u16) {
        if let Some(power) = &mut self.power {
            power.set_rumble(strength);
        }
    }

    pub fn rumble_enabled(&self) -> bool {
        self.state.rumble
    }

    /// The battery as the corners draw it, with the percentage the card asks for.
    fn gauge(&self) -> slot_ui::Gauge {
        slot_ui::Gauge {
            battery: self.battery,
            percent: self.battery_percent,
            display: self.state.battery_display,
        }
    }

    pub fn headphones(&self) -> bool {
        self.headphones
    }

    pub fn dpad_stick(&self) -> bool {
        self.state.dpad_stick
    }

    pub fn ff_speed(&self) -> u8 {
        self.state.ff_speed
    }

    pub fn ff_sound(&self) -> bool {
        self.state.ff_sound
    }

    pub fn runahead(&self) -> u8 {
        self.state.runahead
    }

    pub fn runahead_in_play(&self) -> u8 {
        runahead_for(self.core, self.platform, self.state.runahead)
    }

    pub fn screen_shader(&self) -> Shader {
        self.state.screen(self.playing_platform()).shader
    }

    pub fn colour_correction(&self) -> bool {
        self.colour_correction_for(self.playing_platform())
    }

    pub fn playing_platform(&self) -> Platform {
        self.seated_cart().map_or(self.platform, |c| c.platform)
    }

    pub fn colour_correction_for(&self, platform: Platform) -> bool {
        self.state.screen(platform).colour_correction
    }

    pub fn light(&self) -> bool {
        match &self.state.appearance {
            Appearance::Own(_) => self.own_slot_light.unwrap_or(false),
            look => look.light(),
        }
    }

    /// The slot's look as saved. The frontend loads its strips, and falls back to the plain
    /// dark slot when a set of your own will not load.
    pub fn appearance(&self) -> &Appearance {
        &self.state.appearance
    }

    /// The slot's look, or the plain dark one when a set of your own it names is gone.
    pub fn resolved_appearance(&self) -> Appearance {
        match &self.state.appearance {
            Appearance::Own(name) if !self.own_slots().contains(name) => Appearance::Dark,
            look => look.clone(),
        }
    }

    fn own_slots(&self) -> Vec<String> {
        self.root().map(crate::slot_skin::list).unwrap_or_default()
    }

    /// Whether the slot of your own now shown is pale, which sets the footer's ink.
    pub fn set_own_slot_light(&mut self, light: bool) {
        self.own_slot_light = Some(light);
    }

    pub fn set_quick_theme_faces(&mut self, dim: (TexId, u32, u32), lit: (TexId, u32, u32)) {
        self.quick_theme_faces = Some([dim, lit]);
    }

    pub fn status_ink(&self) -> [u8; 3] {
        match self.phase {
            Phase::Playing { .. } | Phase::Polaroids { .. } => footer_ink(false),
            _ => footer_ink(self.light()),
        }
    }

    pub fn powering_off(&self) -> bool {
        matches!(self.shutdown, Some((PowerChoice::PowerOff, _)))
    }

    fn ready_to(&self, choice: PowerChoice) -> bool {
        matches!(self.shutdown, Some((c, at)) if c == choice && self.now() >= at)
    }

    pub fn ready_to_power_off(&self) -> bool {
        self.ready_to(PowerChoice::PowerOff)
    }

    pub fn ready_to_restart(&self) -> bool {
        self.ready_to(PowerChoice::Restart)
    }

    pub fn ready_to_reload(&self) -> bool {
        self.ready_to(PowerChoice::Reload)
    }

    pub fn shutting_down(&self) -> bool {
        self.shutdown.is_some()
    }

    pub fn restarting(&self) -> bool {
        matches!(self.shutdown, Some((PowerChoice::Restart, _)))
    }

    pub fn restart(&mut self) {
        self.save_clock();
        self.settle_saves();
        self.refuse_upstream_baseos();
        if let Some(power) = &mut self.power {
            power.restart();
        }
    }

    /// One copied to the card while slot ran would otherwise go in at the next start.
    fn refuse_upstream_baseos(&self) {
        if let Some(root) = &self.root {
            crate::update::refuse_upstream_baseos(root);
        }
    }

    /// Settles the saves before slot exits, for whatever started it to start it again.
    pub fn reload(&mut self) {
        self.save_clock();
        self.settle_saves();
    }

    /// Saves everything, as for power off, before slot exits to move the picture to or from a
    /// TV: the screen's size is fixed once it opens, so slot starts again on the new one.
    pub fn switch_display(&mut self) {
        if self.link_active() {
            self.end_link();
        }
        self.close_game_menu();
        self.finish_play_session();
        self.remember_shelf();
        self.flush_resume();
        self.save_clock();
        self.settle_saves();
    }

    /// Says the picture is on a TV, where closing the lid should not put the game to sleep.
    pub fn set_external_display(&mut self, on: bool) {
        self.external_display = on;
    }

    pub fn game_menu_open(&self) -> bool {
        self.game_menu.is_some()
    }

    pub fn game_menu(&self) -> Option<GameMenu> {
        self.game_menu
    }

    pub fn take_link_transport(&mut self) -> Option<(u16, Box<dyn LinkChannel>)> {
        self.link_transport.take()
    }

    pub fn take_link_reload(&mut self) -> Option<(String, &'static str)> {
        match self.reload.take()? {
            LinkReload::Asked(r, serial) => {
                let stem = r.stem.clone();
                self.reload = Some(LinkReload::Loading(r));
                Some((stem, serial))
            }
            LinkReload::Back(r) => {
                let (stem, serial) = (r.stem.clone(), r.from_serial);
                self.reload = Some(LinkReload::Returning(r));
                Some((stem, serial))
            }
            other => {
                self.reload = Some(other);
                None
            }
        }
    }

    /// Whether a core is loading for the link, which the session must not take for dead.
    pub fn link_reloading(&self) -> bool {
        matches!(
            self.reload,
            Some(LinkReload::Loading(_) | LinkReload::Returning(_))
        )
    }

    pub fn link_player(&self) -> Option<u8> {
        self.link_player
    }

    pub fn core_options_open(&self) -> bool {
        self.core_options.is_some()
    }

    /// Whether a page is over the game in place of its menu: the core's options, the TVs to
    /// cast to, the controls, or custom shader parameters.
    pub fn game_page_open(&self) -> bool {
        self.core_options.is_some()
            || self.game_cast.is_some()
            || self.save_backups.is_some()
            || self.controls_over_game()
            || self.shader_params_over_game()
            || self.cheats_page.is_some()
    }

    fn controls_over_game(&self) -> bool {
        self.controls.is_some() && matches!(self.phase, Phase::Playing { .. })
    }

    fn shader_params_over_game(&self) -> bool {
        self.shader_params.is_some() && matches!(self.phase, Phase::Playing { .. })
    }

    /// The map the game in the slot is played with, read again once a map has changed.
    pub fn remap(&mut self) -> Remap {
        let scope = self
            .seated_cart()
            .map(|c| Scope::Game(c.platform, c.stem.clone()));
        match (&self.remap, &self.root) {
            (Some((of, remap)), _) if *of == scope => *remap,
            (_, Some(root)) => {
                let remap = scope
                    .as_ref()
                    .map_or_else(Remap::default, |s| remap::resolve(root, s));
                self.remap = Some((scope, remap));
                remap
            }
            (_, None) => Remap::default(),
        }
    }

    /// The scopes the Controls page offers: every game and the systems on the shelves from the
    /// menu, and every game, the game's system and the game itself over one.
    fn control_scopes(&self) -> Vec<Scope> {
        let mut scopes = vec![Scope::All];
        match (&self.phase, self.seated_cart()) {
            (Phase::Playing { .. }, Some(cart)) => {
                scopes.push(Scope::System(cart.platform));
                scopes.push(Scope::Game(cart.platform, cart.stem.clone()));
            }
            _ => scopes.extend(self.art_platforms().into_iter().map(Scope::System)),
        }
        scopes
    }

    /// Opens the Controls page on the narrowest scope with a map of its own, else, over a game,
    /// on its system, else on every game.
    fn open_controls(&mut self) {
        let Some(root) = self.root.clone() else {
            return self.refuse();
        };
        let scopes = self.control_scopes();
        let over_game = matches!(self.phase, Phase::Playing { .. });
        let scope = (0..scopes.len())
            .rev()
            .find(|&i| remap::read(&root, &scopes[i]).is_some())
            .unwrap_or(usize::from(over_game && scopes.len() > 1));
        let mut controls = Controls {
            scopes,
            scope,
            cursor: 0,
            remap: Remap::default(),
            own: false,
        };
        controls.load(&root);
        if over_game {
            self.in_game_menu = None;
        }
        self.controls = Some(controls);
    }

    fn controls_input(&mut self, action: Action) {
        let (Some(c), Some(root)) = (&mut self.controls, self.root.clone()) else {
            return;
        };
        let rows = Controls::ROWS;
        let step = match action {
            Action::GbaDown(Btn::Up) => {
                c.cursor = (c.cursor + rows - 1) % rows;
                return;
            }
            Action::GbaDown(Btn::Down) => {
                c.cursor = (c.cursor + 1) % rows;
                return;
            }
            Action::GbaDown(Btn::Left) | Action::ShelfLeft => false,
            Action::GbaDown(Btn::Right) | Action::ShelfRight => true,
            Action::GbaDown(Btn::A) if c.cursor == rows - 1 => {
                remap::clear(&root, c.scope());
                c.load(&root);
                self.remap = None;
                return;
            }
            Action::GbaDown(Btn::A) => true,
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.controls = None;
                if matches!(self.phase, Phase::Playing { .. }) {
                    self.in_game_menu = Some(QuickRow::Controls);
                }
                return;
            }
            _ => return,
        };
        match c.cursor {
            0 => {
                let n = c.scopes.len();
                c.scope = if step {
                    (c.scope + 1) % n
                } else {
                    (c.scope + n - 1) % n
                };
                c.load(&root);
            }
            at if at <= remap::BUTTONS.len() => {
                c.remap.step(remap::BUTTONS[at - 1].0, step);
                c.own = true;
                remap::write(&root, c.scope(), &c.remap);
                self.remap = None;
            }
            _ => {}
        }
    }

    fn controls_page(&self, c: &Controls) -> ListPage {
        let row = |label: &str, detail: String| ListRow {
            label: label.into(),
            detail,
            bars: None,
            icon: None,
        };
        let scope = c.scope();
        let status = match (c.own, scope.wider()) {
            (_, None) => "Buttons for all games".into(),
            (true, Some(_)) => format!("Buttons for {}", scope.label()),
            (false, Some(_)) => "The same as a wider choice, until you change one".into(),
        };
        let rows = std::iter::once(row("Applies to", scope.label()))
            .chain(
                remap::BUTTONS
                    .iter()
                    .map(|&(game, name)| row(name, remap::label(c.remap.0[game as usize]).into())),
            )
            .chain(std::iter::once(row(
                "Reset",
                match scope.wider() {
                    Some(_) if c.own => "Use the wider one".into(),
                    None if c.own => "Use the device's".into(),
                    _ => String::new(),
                },
            )))
            .collect();
        ListPage {
            title: "Controls".into(),
            status,
            cursor: c.cursor,
            rows,
            legends: vec![back_legend(), Legend::new(ButtonLegend::Right, "Change")],
        }
    }

    /// Gives the game its cheats, as they were left, for the Cheats page to list. Hardcore
    /// achievements allow none, so a hardcore game is given none.
    pub fn set_cheats(&mut self, cheats: Vec<crate::cheats::Cheat>) {
        self.cheats = cheats;
        self.cheats_page = None;
        self.cheats_pending = false;
    }

    /// The game's cheats once the player has changed one, for the session to give the core and
    /// keep.
    pub fn take_cheats_changed(&mut self) -> Option<Vec<crate::cheats::Cheat>> {
        std::mem::take(&mut self.cheats_pending).then(|| self.cheats.clone())
    }

    fn cheats_input(&mut self, cursor: usize, action: Action) {
        let n = self.cheats.len();
        if n == 0 {
            if matches!(action, Action::GbaDown(Btn::B) | Action::QuickMenu) {
                self.cheats_page = None;
                self.in_game_menu = Some(QuickRow::Cheats);
            }
            return;
        }
        let cursor = cursor.min(n - 1);
        self.cheats_page = Some(cursor);
        match action {
            Action::GbaDown(Btn::Up) => self.cheats_page = Some((cursor + n - 1) % n),
            Action::GbaDown(Btn::Down) => self.cheats_page = Some((cursor + 1) % n),
            Action::GbaDown(Btn::Left | Btn::Right | Btn::A)
            | Action::ShelfLeft
            | Action::ShelfRight => {
                self.cheats[cursor].enabled = !self.cheats[cursor].enabled;
                self.cheats_pending = true;
            }
            Action::GbaDown(Btn::X) => {
                if self.cheats.iter().any(|c| c.enabled) {
                    for c in &mut self.cheats {
                        c.enabled = false;
                    }
                    self.cheats_pending = true;
                }
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.cheats_page = None;
                self.in_game_menu = Some(QuickRow::Cheats);
            }
            _ => {}
        }
    }

    fn cheats_list(&self, cursor: usize) -> ListPage {
        let active = self.cheats.iter().filter(|c| c.enabled).count();
        let status = if active == 0 {
            self.core().text().into()
        } else {
            format!("{active} active · {}", self.core().text())
        };
        let mut legends = vec![back_legend(), Legend::new(ButtonLegend::A, "Toggle")];
        if active > 0 {
            legends.push(Legend::new(ButtonLegend::X, "All Off"));
        }
        ListPage {
            title: "Cheats".into(),
            status,
            cursor: cursor.min(self.cheats.len().saturating_sub(1)),
            rows: self
                .cheats
                .iter()
                .map(|c| ListRow {
                    label: c.desc.clone(),
                    detail: if c.enabled { "On" } else { "Off" }.into(),
                    bars: None,
                    icon: None,
                })
                .collect(),
            legends,
        }
    }

    fn cheats_empty_page(&self) -> TextPage {
        let (sys, game) = match &self.phase {
            Phase::Playing { cart } => (self.playing_platform().dir_name(), cart.as_str()),
            _ => ("SYSTEM", "Game"),
        };
        let body = format!(
            "No cheats found for this game.\n\n\
             Add a RetroArch .cht file on your SD card at:\n\
             Cheats/{sys}/{game}.cht\n\n\
             You can also upload .cht files from your phone in Settings > Network > Upload.\n\n\
             Relaunch the game after adding cheats."
        );
        TextPage {
            title: "Cheats".into(),
            status: self.core().text().into(),
            lines: slot_ui::wrap_text(&body),
            legends: vec![back_legend()],
        }
    }

    /// Whether the player asked for the core's options, for the session to fetch them.
    pub fn take_core_options_wanted(&mut self) -> bool {
        std::mem::take(&mut self.core_options_wanted)
    }

    /// Opens the core options page on what the core declared, or refuses when it declared none.
    pub fn show_core_options(&mut self, options: Vec<CoreOption>) {
        if options.is_empty() || !matches!(self.phase, Phase::Playing { .. }) {
            return self.refuse();
        }
        self.core_options = Some((options, 0));
    }

    /// The option the player last changed, for the session to hand the core and keep.
    pub fn take_core_option(&mut self) -> Option<(String, String)> {
        self.core_option_pending.take()
    }

    fn core_options_input(&mut self, action: Action) {
        let Some((options, cursor)) = &mut self.core_options else {
            return;
        };
        let step = match action {
            Action::GbaDown(Btn::Up) => {
                *cursor = (*cursor + options.len() - 1) % options.len();
                return;
            }
            Action::GbaDown(Btn::Down) => {
                *cursor = (*cursor + 1) % options.len();
                return;
            }
            Action::GbaDown(Btn::Left) | Action::ShelfLeft => -1,
            Action::GbaDown(Btn::Right) | Action::ShelfRight | Action::GbaDown(Btn::A) => 1,
            Action::GbaDown(Btn::B) | Action::CoreOptions | Action::QuickMenu => {
                self.core_options = None;
                return;
            }
            _ => return,
        };
        let o = &mut options[*cursor];
        let at = o.values.iter().position(|v| *v == o.value).unwrap_or(0) as isize;
        let n = o.values.len() as isize;
        o.value = o.values[(at + step).rem_euclid(n) as usize].clone();
        self.core_option_pending = Some((o.key.clone(), o.value.clone()));
    }

    fn core_options_page(&self, options: &[CoreOption], cursor: usize) -> ListPage {
        ListPage {
            title: "Core Options".into(),
            status: self.core().text().into(),
            cursor,
            rows: options
                .iter()
                .map(|o| ListRow {
                    label: o.label.clone(),
                    detail: o.value.clone(),
                    bars: None,
                    icon: None,
                })
                .collect(),
            legends: vec![back_legend(), Legend::new(ButtonLegend::Right, "Change")],
        }
    }

    pub fn take_colour_correction(&mut self) -> Option<bool> {
        self.colour_pending.take()
    }

    pub fn gb_palette(&self) -> Option<GbPalette> {
        self.state.gb_palettes.then_some(self.state.gb_palette)
    }

    pub fn set_palette_live(&mut self, live: bool) {
        self.palette_live = live;
    }

    pub fn palette_live(&self) -> bool {
        self.palette_live
    }

    pub fn take_gb_palette(&mut self) -> Option<GbPalette> {
        self.palette_pending.take()
    }

    pub fn core(&self) -> Core {
        self.core
    }

    pub fn link_reload_done(&mut self) {
        let Some((reload, fallback)) = self.reload.take().map(LinkReload::into_job) else {
            return;
        };
        if fallback {
            self.link_choices.insert(reload.stem, reload.from);
            self.close_game_menu();
            return self.refuse();
        }
        if reload.cancelled {
            return self.close_game_menu();
        }
        let since = match self.game_menu {
            Some(GameMenu::Working { since, .. }) => since,
            _ => self.now(),
        };
        self.start_link_from(
            LinkStarter::spawn(reload.role.role(), link_port()),
            reload.role.client_id(),
            since,
        );
    }

    pub fn link_reload_failed(&mut self) {
        let Some((reload, fallback)) = self.reload.take().map(LinkReload::into_job) else {
            return;
        };
        if !fallback {
            self.reload = Some(LinkReload::Back(reload));
            return;
        }
        self.link_choices.insert(reload.stem, reload.from);
        self.refuse_seated();
    }

    pub fn selected_cart(&self) -> Option<&Cart> {
        self.shelf().carts.get(self.shelf().index)
    }

    pub fn selected_stem(&self) -> Option<&str> {
        if !self.shelf_visible(self.shelf_at) {
            return None;
        }
        self.shelf()
            .carts
            .get(self.shelf().index)
            .map(|c| c.stem.as_str())
    }

    pub fn battery(&self) -> Option<Battery> {
        self.battery
    }

    pub fn poweroff(&mut self) {
        self.save_clock();
        self.settle_saves();
        self.refuse_upstream_baseos();
        if let Some(power) = &mut self.power {
            power.poweroff();
        }
    }

    pub fn note_input(&mut self, now: Millis) {
        self.idle.input(now);
    }

    pub fn apply(&mut self, action: Action) {
        self.note_input(self.now());
        let before = (self.feel(), self.state.clone());
        self.act(action);
        self.answer(action, before);
    }

    /// Where the player is in the menus, or None while a cart goes in or out or the screen is
    /// off, which have their own sounds or none. A game with no menu over it is the top.
    fn feel(&self) -> Option<Feel> {
        let hops = |row: QuickRow| {
            std::iter::successors(row.parent(), |r| r.parent())
                .take(8)
                .count()
        };
        let (depth, spot) = match &self.phase {
            Phase::Shelf => match &self.letters {
                Some(letters) if !letters.closing() => (1, letters.lit().to_string()),
                _ => (0, self.shelf().index.to_string()),
            },
            Phase::QuickMenu { row } => (1 + hops(*row), format!("{row:?}")),
            Phase::About => (2, String::new()),
            Phase::SetClock { picker, .. } => (3, format!("{picker:?}")),
            Phase::Networks { cursor, .. }
            | Phase::Devices { cursor }
            | Phase::Casting { cursor }
            | Phase::Services { cursor, .. }
            | Phase::Updates { cursor }
            | Phase::CoreDownloads { cursor }
            | Phase::GameArt { cursor, .. } => (3, cursor.to_string()),
            Phase::Cores { cursor } | Phase::Search { cursor } => (1, cursor.to_string()),
            Phase::Bios { cursor } => (1, cursor.to_string()),
            Phase::Info { page } => (1, page.to_string()),
            Phase::Kiosk { page } => (3, format!("{page:?}")),
            Phase::Romm { page, .. } => (
                match page {
                    RommPage::Main { .. } => 3,
                    _ => 4,
                },
                format!("{page:?}"),
            ),
            Phase::Playtime { cursor, sort } => (2, format!("{cursor}:{sort:?}")),
            Phase::Retroshelf { page, .. } => (
                match page {
                    RetroshelfPage::Main { .. } => 3,
                    RetroshelfPage::SignIn => 4,
                },
                format!("{page:?}"),
            ),
            Phase::Trophies(t) => (
                3 + usize::from(
                    matches!(t.mode, crate::trophies::TrophyViewMode::Game(_))
                        || t.picker.is_some(),
                ),
                format!("{:?}:{:?}:{}:{:?}", t.scope, t.mode, t.cursor, t.picker),
            ),
            Phase::Keyboard { keys, .. } => (4 + usize::from(keys.help()), format!("{keys:?}")),
            Phase::TailscaleLogin | Phase::SyncthingId => (4, String::new()),
            Phase::Upload { note } => (4, format!("{note:?}")),
            Phase::Apps => (4, String::new()),
            Phase::StickLed(edit) => (4, format!("{edit:?}")),
            Phase::Polaroids { .. } => (
                1,
                format!("{:?}", self.polaroids.as_ref().map(Polaroids::dots)),
            ),
            Phase::Playing { .. } => match (&self.game_menu, self.in_game_menu) {
                (Some(menu), _) => (1, format!("{menu:?}")),
                (None, Some(row)) => (1 + hops(row), format!("{row:?}")),
                (None, None) => (0, String::new()),
            },
            Phase::Inserting { .. }
            | Phase::Ejecting { .. }
            | Phase::AppInserting { .. }
            | Phase::AppEjecting { .. }
            | Phase::Doze { .. } => return None,
        };
        Some(Feel {
            depth,
            shelf: self.shelf_at,
            spot,
        })
    }

    /// The click for what `action` did: in a page, back out of one, along a list, to another
    /// shelf, or a setting changed. A on a page of actions clicks whatever it starts.
    fn answer(&mut self, action: Action, (before, state): (Option<Feel>, SlotState)) {
        // Only the buttons that work the menus: not volume, the screen's light or the hotkeys.
        let menu_button = matches!(
            action,
            Action::GbaDown(_)
                | Action::ShelfLeft
                | Action::ShelfRight
                | Action::QuickMenu
                | Action::GameMenu
                | Action::CoreOptions
                | Action::Polaroids
        );
        let (true, Some(before), Some(after)) = (menu_button, before, self.feel()) else {
            return;
        };
        // The game's own buttons.
        if before.depth == 0 && after.depth == 0 && matches!(self.phase, Phase::Playing { .. }) {
            return;
        }
        let on_page = matches!(
            self.phase,
            Phase::Networks { .. }
                | Phase::Devices { .. }
                | Phase::Casting { .. }
                | Phase::Services { .. }
                | Phase::Updates { .. }
                | Phase::CoreDownloads { .. }
                | Phase::GameArt { .. }
                | Phase::Cores { .. }
                | Phase::Search { .. }
                | Phase::Kiosk { .. }
        );
        let sfx = match () {
            _ if after.depth > before.depth => Sfx::Open,
            _ if after.depth < before.depth => Sfx::Back,
            _ if after.shelf != before.shelf => Sfx::Shelf,
            _ if after.spot != before.spot => Sfx::Move,
            _ if self.state != state => Sfx::Toggle,
            _ if on_page && action == Action::GbaDown(Btn::A) => Sfx::Open,
            _ => return,
        };
        self.cue(sfx);
        if sfx == Sfx::Toggle {
            self.buzz(BUZZ_TOGGLE_MS, 0);
        }
    }

    /// Plays a menu sound, unless they are off or the cart is making its own.
    fn cue(&mut self, sfx: Sfx) {
        if !self.state.menu_sounds || self.sfx.is_some_and(Sfx::is_cart) {
            return;
        }
        self.sfx = Some(sfx);
    }

    /// Runs the motor for `ms`, starting `after` from now, unless the menus are not to.
    fn buzz(&mut self, ms: Millis, after: Millis) {
        if !self.state.haptics {
            return;
        }
        self.buzz = Some(Buzz {
            at: self.now() + after,
            ms,
        });
    }

    pub fn take_buzz(&mut self) -> Option<Buzz> {
        self.buzz.take()
    }

    pub fn take_screenshot_due(&mut self) -> bool {
        std::mem::take(&mut self.screenshot_due)
    }

    pub fn screenshot_saved(&mut self, ok: bool) {
        let toast = match ok {
            true => Toast::ScreenshotSaved,
            false => Toast::ScreenshotFailed,
        };
        self.hud.toast(toast, self.now());
        if ok {
            self.buzz(BUZZ_TOGGLE_MS, 0);
            if let Some(apps) = &mut self.apps {
                apps.refresh_pictures();
            }
        }
    }

    fn act(&mut self, action: Action) {
        self.track_held_dir(action);
        if self.launch_error.is_some()
            && matches!(action, Action::GbaDown(_))
            && matches!(self.phase, Phase::Shelf)
        {
            self.launch_error = None;
            return;
        }
        match action {
            Action::Screenshot => {
                if !matches!(self.phase, Phase::Doze { .. }) {
                    self.screenshot_due = true;
                }
                return;
            }
            Action::LidClose | Action::LidOpen if self.external_display => return,
            Action::LidClose => return self.doze(),
            Action::LidOpen => return self.wake(),
            Action::PowerPress | Action::PowerTap if self.now() < self.suppress_power_until => {
                return;
            }
            Action::PowerPress => {
                if self.link_active() {
                    self.end_link();
                    return;
                }
                self.woke_on_press = matches!(self.phase, Phase::Doze { .. });
                if self.woke_on_press {
                    self.wake();
                }
                return self.flush_resume();
            }
            Action::PowerTap => return self.power_press(),
            Action::PowerHold => return self.hold_power(),
            Action::PowerOff => return,
            _ => {}
        }
        if let Phase::SetClock {
            picker, from_menu, ..
        } = &mut self.phase
        {
            match action {
                Action::GbaDown(Btn::Left) | Action::ShelfLeft => picker.left(),
                Action::GbaDown(Btn::Right) | Action::ShelfRight => picker.right(),
                Action::GbaDown(Btn::Up) => picker.up(),
                Action::GbaDown(Btn::Down) => picker.down(),
                Action::GbaDown(Btn::A) | Action::Insert => self.confirm_clock(),
                Action::GbaDown(Btn::B) if *from_menu => {
                    self.phase = Phase::QuickMenu {
                        row: QuickRow::DateTime,
                    }
                }
                _ => {}
            }
            return;
        }
        if self.adjust(action) {
            return;
        }
        if let Action::GbaUp(b @ (Btn::Left | Btn::Right)) = action {
            if self.letters_hold.is_some_and(|(held, _)| held == b) {
                self.letters_hold = None;
            }
            match b {
                Btn::Left => self.shelf_mut().release_left(),
                _ => self.shelf_mut().release_right(),
            }
        }
        if self.studio.is_some() {
            return self.studio_input(action);
        }
        if self.studio_browser.is_some() && !matches!(self.phase, Phase::Keyboard { .. }) {
            return self.studio_browser_input(action);
        }
        if self.game_menu.is_some() {
            return self.game_menu_input(action);
        }
        if self.side.is_some() {
            if action != Action::Eject {
                return self.side_input(action);
            }
            self.side = None;
        }
        if self.controls.is_some() {
            if action != Action::Eject {
                return self.controls_input(action);
            }
            self.controls = None;
        }
        if self.shader_params.is_some() {
            if action != Action::Eject {
                return self.shader_params_input(action);
            }
            self.shader_params = None;
        }
        if self.core_options.is_some() && matches!(self.phase, Phase::Playing { .. }) {
            if action != Action::Eject {
                return self.core_options_input(action);
            }
            self.core_options = None;
        }
        if let (Some(cursor), Phase::Playing { .. }) = (self.cheats_page, &self.phase) {
            if action != Action::Eject {
                return self.cheats_input(cursor, action);
            }
            self.cheats_page = None;
        }
        if self.save_backups.is_some() && matches!(self.phase, Phase::Playing { .. }) {
            if action != Action::Eject {
                return self.save_backups_input(action);
            }
            self.save_backups = None;
        }
        if let (Some(cursor), Phase::Playing { .. }) = (self.game_cast, &self.phase) {
            if action != Action::Eject {
                return self.game_cast_input(cursor, action);
            }
            self.game_cast = None;
        }
        if let (Some(row), Phase::Playing { .. }) = (self.in_game_menu, &self.phase) {
            if action != Action::Eject {
                return self.in_game_menu_input(row, action);
            }
        }
        let now = self.now();
        match self.phase {
            Phase::Shelf => match action {
                _ if self.letters_open() => self.letters_input(action),
                Action::GbaDown(Btn::Start) if !self.kiosk.active => self.open_core_list(),
                Action::GbaDown(Btn::Up) => self.jump_letter(-1),
                Action::GbaDown(Btn::Down) => self.jump_letter(1),
                Action::ShelfLeft => self.shelf_mut().hold_left(now),
                Action::ShelfRight => self.shelf_mut().hold_right(now),
                Action::GbaDown(b @ (Btn::Left | Btn::Right)) => {
                    self.letters_hold = Some((b, now));
                    match b {
                        Btn::Left => self.shelf_mut().hold_left(now),
                        _ => self.shelf_mut().hold_right(now),
                    }
                }
                Action::QuickMenu if self.kiosk.active => self.open_kiosk_unlock(),
                Action::QuickMenu => self.open_quick_menu(),
                Action::GbaDown(Btn::A) => self.play_held = Some(now),
                Action::GbaUp(Btn::A) => {
                    if self.play_held.take().is_some() {
                        self.insert(!self.state.eject_save);
                    }
                }
                Action::Insert => self.insert(!self.state.eject_save),
                Action::GbaDown(Btn::L1) => self.switch_shelf(-1),
                Action::GbaDown(Btn::R1) => self.switch_shelf(1),
                Action::GbaDown(Btn::Y) if !self.kiosk.active => self.toggle_favorite(),
                Action::GbaDown(Btn::X) => self.open_search(false),
                Action::GbaDown(Btn::B) if self.kiosk.active => self.open_info(),
                Action::GbaDown(Btn::B) => self.hide_held = Some(now),
                Action::GbaUp(Btn::B) => {
                    if self.hide_held.take().is_some() {
                        self.open_info();
                    }
                }
                Action::GbaDown(Btn::Select)
                    if !self.kiosk.active && self.update_offer().is_some() =>
                {
                    self.update_seen = true;
                    self.phase = Phase::Updates { cursor: 0 };
                }
                Action::GbaDown(Btn::Select) if self.can_open_studio() => {
                    self.open_studio();
                }
                _ => {}
            },
            Phase::Inserting { .. } if action == Action::Eject => self.eject(),
            Phase::Playing { .. } => match action {
                Action::GbaDown(Btn::L1) if self.slot_owns_the_shoulders() => {
                    self.set_picture(VideoMode::Stretch)
                }
                Action::GbaDown(Btn::R1) if self.slot_owns_the_shoulders() => {
                    self.set_picture(VideoMode::Actual)
                }
                Action::Eject => self.eject(),
                Action::QuickMenu if self.kiosk.active => self.eject(),
                Action::GameMenu | Action::CoreOptions | Action::Polaroids if self.kiosk.active => {
                }
                Action::GameMenu => self.game_menu_shortcut(),
                Action::CoreOptions => self.core_options_wanted = true,
                Action::QuickMenu | Action::Polaroids if !self.may_pause() => {}
                Action::QuickMenu => {
                    self.refresh_save_backups();
                    self.tap_in_game_menu(Some(QuickRow::PLAY[0]))
                }
                Action::Polaroids => self.double_tap_states(),
                Action::SaveState => self.save_state(),
                Action::LoadState => self.load_newest(),
                Action::RewindStart if !self.may_rewind() => self.refuse(),
                Action::FfStart if !self.may_fast_forward() => self.refuse(),
                _ => {}
            },
            Phase::Polaroids { .. } => match action {
                Action::ShelfLeft | Action::GbaDown(Btn::Left) => self.flick(Polaroids::left),
                Action::ShelfRight | Action::GbaDown(Btn::Right) => self.flick(Polaroids::right),
                Action::GbaDown(Btn::A) => self.load_selected(),
                Action::GbaDown(Btn::B) | Action::Polaroids => self.close_polaroids(),
                Action::GbaDown(Btn::X) => self.undo(self.now()),
                Action::GbaDown(Btn::Y) => self.delete_selected(),
                _ => {}
            },
            Phase::About if action == Action::GbaDown(Btn::B) || action == Action::QuickMenu => {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::About,
                }
            }
            Phase::About if action == Action::GbaDown(Btn::X) => {
                self.about_back = !self.about_back;
            }
            Phase::QuickMenu { row } => self.quick_menu_input(row, action),
            Phase::Networks { cursor, .. } => self.networks_input(cursor, action),
            Phase::Devices { cursor } => self.devices_input(cursor, action),
            Phase::Casting { cursor } => self.cast_input(cursor, action),
            Phase::Services { cursor, .. } => self.services_input(cursor, action),
            Phase::TailscaleLogin => self.tailscale_login_input(action),
            Phase::SyncthingId => self.syncthing_id_input(action),
            Phase::Upload { .. } => self.upload_input(action),
            Phase::Apps => self.apps_input(action),
            Phase::StickLed(edit) => self.stick_led_input(edit, action),
            Phase::Updates { cursor } => self.updates_input(cursor, action),
            Phase::CoreDownloads { cursor } => self.core_downloads_input(cursor, action),
            Phase::GameArt { cursor, .. } => self.game_art_input(cursor, action),
            Phase::Romm { page, .. } => self.romm_input(page, action),
            Phase::Playtime { cursor, sort } => self.playtime_input(cursor, sort, action),
            Phase::Retroshelf { page, .. } => self.retroshelf_input(page, action),
            Phase::Cores { cursor } => self.cores_input(cursor, action),
            Phase::Bios { cursor } => self.bios_input(cursor, action),
            Phase::Search { cursor } => self.search_input(cursor, action),
            Phase::Info { page } => self.info_input(page, action),
            Phase::Kiosk { page } => self.kiosk_input(page, action),
            Phase::Trophies(_) => self.trophies_input(action),
            Phase::Keyboard { .. } => self.keyboard_input(action),
            _ => {}
        }
    }

    fn wanted(&self) -> Wanted {
        Wanted {
            ssh: self.state.ssh,
            samba: self.state.samba,
            syncthing: self.state.syncthing,
            tailscale: self.state.tailscale,
            vpn: self.state.vpn.clone(),
            password: self.state.password.clone(),
        }
    }

    /// Saves the services' settings and has them put into effect.
    fn services_changed(&mut self) {
        self.persist();
        if let Some(services) = &self.services {
            services.want(self.wanted());
        }
    }

    pub fn services_view(&self) -> &ServicesView {
        &self.services_view
    }

    fn tunnels(&self) -> Vec<String> {
        self.root
            .as_deref()
            .map(crate::wireguard::tunnels)
            .unwrap_or_default()
    }

    fn services_input(&mut self, cursor: usize, action: Action) {
        let n = ServiceRow::ALL.len();
        let cursor = cursor.min(n - 1);
        let (cursor, note) = match action {
            Action::GbaDown(Btn::Up) => ((cursor + n - 1) % n, None),
            Action::GbaDown(Btn::Down) => ((cursor + 1) % n, None),
            Action::GbaDown(Btn::A) => match self.change_service(ServiceRow::ALL[cursor], cursor) {
                Some(note) => (cursor, note),
                None => return,
            },
            Action::GbaDown(Btn::X)
                if ServiceRow::ALL[cursor] == ServiceRow::Syncthing
                    && self.services_view.syncthing_id.is_some() =>
            {
                self.phase = Phase::SyncthingId;
                return;
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::Services,
                };
                return;
            }
            _ => return,
        };
        self.phase = Phase::Services { cursor, note };
    }

    /// Changes what `row` is for. None when it has gone to another page, else the note to
    /// show, if any.
    fn change_service(&mut self, row: ServiceRow, cursor: usize) -> Option<Option<String>> {
        let password = |then: Option<ServiceRow>| Phase::Keyboard {
            keys: Keyboard::new(
                KeyLayout::General,
                "Root Password",
                Some("For SSH, file sharing and Syncthing"),
                "",
            ),
            typing: Typing::RootPassword { then },
            cursor,
        };
        match row {
            ServiceRow::Ssh => self.state.ssh = !self.state.ssh,
            ServiceRow::Sharing if !self.state.samba && self.state.password.is_none() => {
                self.phase = password(Some(row));
                return None;
            }
            ServiceRow::Sharing => self.state.samba = !self.state.samba,
            ServiceRow::Syncthing if !self.state.syncthing && self.state.password.is_none() => {
                self.phase = password(Some(row));
                return None;
            }
            ServiceRow::Syncthing => {
                self.state.syncthing = !self.state.syncthing;
                if self.state.syncthing {
                    let note = self.stop_romm_saves();
                    self.services_changed();
                    return Some(note);
                }
            }
            ServiceRow::Tailscale => match (self.state.tailscale, &self.services_view.tailnet) {
                (true, Tailnet::SignIn(_)) => {
                    self.phase = Phase::TailscaleLogin;
                    return None;
                }
                (on, _) => self.state.tailscale = !on,
            },
            ServiceRow::Vpn => {
                let tunnels = self.tunnels();
                if tunnels.is_empty() {
                    return Some(Some(format!(
                        "Put WireGuard configs in {} on the card",
                        crate::wireguard::WG_DIR
                    )));
                }
                // Off, then each tunnel in turn, then off again.
                let at = self
                    .state
                    .vpn
                    .as_ref()
                    .and_then(|v| tunnels.iter().position(|t| t == v));
                self.state.vpn = match at {
                    None => tunnels.first().cloned(),
                    Some(i) => tunnels.get(i + 1).cloned(),
                };
            }
            ServiceRow::Password => {
                self.phase = password(None);
                return None;
            }
        }
        self.services_changed();
        Some(None)
    }

    fn services_page(&self, cursor: usize, note: Option<&str>) -> ListPage {
        let v = &self.services_view;
        let on = |b: bool| if b { "On" } else { "Off" }.to_string();
        let rows: Vec<ListRow> = ServiceRow::ALL
            .iter()
            .map(|row| {
                let (label, detail) = match row {
                    ServiceRow::Ssh => ("SSH", on(self.state.ssh)),
                    ServiceRow::Sharing => ("File sharing", on(self.state.samba)),
                    ServiceRow::Syncthing => ("Syncthing", on(self.state.syncthing)),
                    ServiceRow::Tailscale => (
                        "Tailscale",
                        match (&v.tailnet, self.state.tailscale) {
                            (_, false) | (Tailnet::Off, _) => "Off".into(),
                            (Tailnet::Starting, _) => "Starting".into(),
                            (Tailnet::SignIn(_), _) => "Sign in".into(),
                            (Tailnet::Approval, _) => "Needs approval".into(),
                            (Tailnet::Running(ip), _) => ip.clone().unwrap_or_else(|| "On".into()),
                        },
                    ),
                    ServiceRow::Vpn => (
                        "VPN",
                        match (&self.state.vpn, &v.vpn) {
                            (None, _) => "Off".into(),
                            (Some(name), Some(up)) if name == up => name.clone(),
                            (Some(_), _) if v.busy.is_some() => "Connecting".into(),
                            (Some(_), _) => "Not connected".into(),
                        },
                    ),
                    ServiceRow::Password => (
                        "Password",
                        match self.state.password {
                            Some(_) => "Set".into(),
                            None => "BaseOS's".into(),
                        },
                    ),
                };
                ListRow {
                    label: label.into(),
                    detail,
                    bars: None,
                    icon: None,
                }
            })
            .collect();
        let row = ServiceRow::ALL[cursor.min(ServiceRow::ALL.len() - 1)];
        let address = match &self.wifi_view.ip {
            Some(ip) if row == ServiceRow::Syncthing && v.syncthing_id.is_some() => {
                format!("http://{ip}:8384   user root")
            }
            Some(ip) => format!("root@{}.local   {ip}", crate::services::hostname()),
            None => "Connect to Wi-Fi to reach these".into(),
        };
        let status = match (note, &v.busy, &v.error) {
            (Some(note), ..) if !note.is_empty() => note.to_string(),
            (_, Some(busy), _) => busy.clone(),
            (_, None, Some(error)) => error.clone(),
            _ => address,
        };
        let turn = |on: bool| if on { "Turn Off" } else { "Turn On" };
        let action = match row {
            ServiceRow::Ssh => turn(self.state.ssh),
            ServiceRow::Sharing => turn(self.state.samba),
            ServiceRow::Syncthing => turn(self.state.syncthing),
            ServiceRow::Tailscale => match &v.tailnet {
                Tailnet::SignIn(_) if self.state.tailscale => "Sign In",
                _ => turn(self.state.tailscale),
            },
            ServiceRow::Vpn => match self.state.vpn {
                Some(_) => "Change Tunnel",
                None => "Turn On",
            },
            ServiceRow::Password => match self.state.password {
                Some(_) => "Change Password",
                None => "Set Password",
            },
        };
        let mut legends = with_action(Some(action));
        if row == ServiceRow::Syncthing && v.syncthing_id.is_some() {
            legends.insert(1, Legend::new(ButtonLegend::X, "Show ID"));
        }
        ListPage {
            title: "Services".into(),
            status,
            cursor: cursor.min(rows.len() - 1),
            rows,
            legends,
        }
    }

    /// The systems with games on the card, in shelf order.
    fn art_platforms(&self) -> Vec<Platform> {
        self.shelves
            .iter()
            .filter_map(|(rack, shelf)| match rack {
                Rack::Of(p)
                    if !matches!(p, Platform::Ports | Platform::Apps)
                        && !shelf.carts.is_empty() =>
                {
                    Some(*p)
                }
                _ => None,
            })
            .collect()
    }

    /// A system's games, or every system's for None, and which of them have a label: one found
    /// at boot or one made since.
    fn art_carts(&self, platform: Option<Platform>) -> Vec<(Cart, bool)> {
        let made = &self.scrape_view.made;
        self.shelves
            .iter()
            .filter(|(rack, _)| match (rack, platform) {
                (Rack::Of(p), Some(want)) => *p == want,
                (Rack::Of(p), None) => !matches!(p, Platform::Ports | Platform::Apps),
                _ => false,
            })
            .flat_map(|(_, shelf)| shelf.carts.iter())
            .map(|c| {
                let has = c.label.is_some()
                    || made
                        .iter()
                        .any(|(p, stem)| *p == c.platform && *stem == c.stem);
                (c.clone(), has)
            })
            .collect()
    }

    /// The games Game Art has work for: those with no label, and those with one but no info yet,
    /// which it fills in without touching the label.
    fn art_wanted(&self, platform: Option<Platform>) -> Vec<Cart> {
        let info = matches!(self.ss_state, SsState::On(_)) && !self.romm_conf.art_from_romm();
        let asked = |c: &Cart| {
            self.root
                .as_deref()
                .is_none_or(|root| crate::info::asked(root, c.platform, &c.stem))
        };
        self.art_carts(platform)
            .into_iter()
            .filter(|(c, has)| !has || (info && c.label.is_some() && !asked(c)))
            .map(|(c, _)| c)
            .collect()
    }

    /// Saves a ScreenScraper login typed in on the device; a note if it could not be.
    fn save_ss_login(&mut self, user: &str, password: &str) -> Option<String> {
        let root = self.root.clone()?;
        let saved = crate::scrape::save_ss_login(&root, user, password);
        self.ss_state = crate::scrape::ss_state(&root);
        saved
            .err()
            .map(|e| format!("Could not save the login: {e}"))
    }

    fn game_art_input(&mut self, cursor: usize, action: Action) {
        let platforms = self.art_platforms();
        // All systems, each system, Clear All Art, then the ScreenScraper sign in.
        let n = platforms.len() + 3;
        let cursor = cursor.min(n - 1);
        let asked = matches!(&self.phase, Phase::GameArt { note: Some(n), .. } if n == CLEAR_ASK);
        let (cursor, note) = match action {
            Action::GbaDown(Btn::Up) => ((cursor + n - 1) % n, None),
            Action::GbaDown(Btn::Down) => ((cursor + 1) % n, None),
            Action::GbaDown(Btn::A) if cursor == n - 2 && self.scrape_view.running => {
                (cursor, Some("Wait for the search to finish".to_string()))
            }
            Action::GbaDown(Btn::A) if cursor == n - 2 && !asked => {
                (cursor, Some(CLEAR_ASK.to_string()))
            }
            Action::GbaDown(Btn::A) if cursor == n - 2 => {
                let gone = self.clear_art();
                let s = if gone == 1 { "" } else { "s" };
                (cursor, Some(format!("Took {gone} label{s} off the card")))
            }
            Action::GbaDown(Btn::A) if cursor == n - 1 => {
                let user = match &self.ss_state {
                    SsState::NoDevId(u) | SsState::On(Some(u)) => u.clone(),
                    _ => String::new(),
                };
                self.phase = Phase::Keyboard {
                    keys: Keyboard::new(
                        KeyLayout::General,
                        "ScreenScraper",
                        Some("Username, or leave empty to sign out"),
                        &user,
                    ),
                    typing: Typing::SsUser,
                    cursor,
                };
                return;
            }
            Action::GbaDown(Btn::A) if !self.scrape_view.running => {
                let which = cursor.checked_sub(1).map(|i| platforms[i]);
                let missing = self.art_wanted(which);
                if missing.is_empty() {
                    (cursor, Some("Every game here has a label".to_string()))
                } else {
                    if let Some(scraper) = &self.scraper {
                        scraper.fetch(missing);
                        self.scrape_view = scraper.view();
                    }
                    (cursor, None)
                }
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::GameArt,
                };
                return;
            }
            _ => return,
        };
        self.phase = Phase::GameArt { cursor, note };
    }

    pub fn scrape_view(&self) -> &ScrapeView {
        &self.scrape_view
    }

    fn game_art_page(&self, cursor: usize, note: Option<&str>) -> ListPage {
        let v = &self.scrape_view;
        let count = |platform: Option<Platform>| {
            let carts = self.art_carts(platform);
            let has = carts.iter().filter(|(_, has)| *has).count();
            format!("{has} of {}", carts.len())
        };
        let platforms = self.art_platforms();
        let missing =
            |platform: Option<Platform>| self.art_carts(platform).iter().any(|(_, has)| !has);
        let rows: Vec<ListRow> = std::iter::once(ListRow {
            label: "All systems".into(),
            detail: count(None),
            bars: None,
            icon: None,
        })
        .chain(platforms.iter().map(|&p| ListRow {
            label: p.name().into(),
            detail: count(Some(p)),
            bars: None,
            icon: None,
        }))
        .chain(std::iter::once(ListRow {
            label: "Clear All Art".into(),
            detail: String::new(),
            bars: None,
            icon: None,
        }))
        .chain(std::iter::once(ListRow {
            label: "ScreenScraper".into(),
            detail: match &self.ss_state {
                SsState::Off | SsState::On(None) => "Sign in".into(),
                SsState::NoDevId(user) | SsState::On(Some(user)) => user.clone(),
            },
            bars: None,
            icon: None,
        }))
        .collect();
        let on_ss = cursor >= rows.len() - 1;
        let made = v.made.len();
        let status = match () {
            _ if v.running => format!(
                "Finding art for {} ({} of {})",
                v.current.as_deref().unwrap_or("..."),
                (v.done + 1).min(v.total),
                v.total
            ),
            _ if note.is_some() => note.unwrap_or_default().to_string(),
            _ if v.error.is_some() => v.error.clone().unwrap_or_default(),
            _ if v.skipped > 0 => format!(
                "Skipped {} game{} ScreenScraper turned away",
                v.skipped,
                if v.skipped == 1 { "" } else { "s" }
            ),
            _ if made > 0 => format!(
                "Added {made} label{} to the shelves",
                if made == 1 { "" } else { "s" }
            ),
            _ if v.missed > 0 => format!(
                "No art found for {} game{}",
                v.missed,
                if v.missed == 1 { "" } else { "s" }
            ),
            _ if self.romm_conf.art_from_romm() => "Art from RomM".into(),
            _ => match &self.ss_state {
                SsState::On(_) => "Art from ScreenScraper and libretro".into(),
                SsState::NoDevId(_) => {
                    "Signed in, but ScreenScraper needs unslot's developer ID".into()
                }
                SsState::Off => "Art from libretro-thumbnails".into(),
            },
        };
        let action = match () {
            _ if on_ss => Some(match self.ss_state {
                SsState::Off | SsState::On(None) => "Sign In",
                SsState::NoDevId(_) | SsState::On(Some(_)) => "Change Account",
            }),
            _ if cursor == rows.len() - 2 => (!v.running).then_some("Clear"),
            _ if v.running => None,
            _ => missing(
                cursor
                    .checked_sub(1)
                    .and_then(|i| platforms.get(i).copied()),
            )
            .then_some("Find Missing Art"),
        };
        ListPage {
            title: "Game Art".into(),
            status,
            cursor: cursor.min(rows.len() - 1),
            rows,
            legends: with_action(action),
        }
    }

    /// Keeps a RomM server typed in, signing out of the last when it is another. A note if it
    /// could not be kept.
    fn set_romm_server(&mut self, server: String) -> Option<String> {
        let root = self.root.clone()?;
        let mut conf = crate::romm::read(&root);
        if conf.server != server {
            conf = crate::romm::Conf {
                server,
                art: conf.art,
                ..crate::romm::Conf::default()
            };
            if let Some(romm) = &self.romm {
                romm.forget();
            }
        }
        let saved = crate::romm::write(&root, &conf);
        self.romm_conf = conf;
        saved
            .err()
            .map(|e| format!("Could not save the server: {e}"))
    }

    fn romm_input(&mut self, page: RommPage, action: Action) {
        let back = matches!(action, Action::GbaDown(Btn::B) | Action::QuickMenu);
        let step = |cursor: usize, n: usize| match action {
            Action::GbaDown(Btn::Up) => Some((cursor + n - 1) % n),
            Action::GbaDown(Btn::Down) => Some((cursor + 1) % n),
            _ => None,
        };
        let shelves = self.romm_view.shelves.clone().unwrap_or_default();
        let (page, note) = match page {
            RommPage::Main { .. } if back => {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::Romm,
                };
                return;
            }
            RommPage::Main { cursor } => match (cursor, action) {
                _ if step(cursor, 5).is_some() => (
                    RommPage::Main {
                        cursor: step(cursor, 5).unwrap_or(0),
                    },
                    None,
                ),
                (0, Action::GbaDown(Btn::A)) => {
                    let server = self.romm_conf.server.clone();
                    self.phase = Phase::Keyboard {
                        keys: Keyboard::new(
                            KeyLayout::General,
                            "RomM Server",
                            Some("Its address, as host:port"),
                            crate::romm::host(&server),
                        ),
                        typing: Typing::RommServer,
                        cursor: 0,
                    };
                    return;
                }
                (1, Action::GbaDown(Btn::A)) if self.romm_conf.signed_in() => {
                    let note = match self.root.as_deref().map(crate::romm::sign_out) {
                        Some(Ok(())) => "Signed out of RomM".to_string(),
                        Some(Err(e)) => format!("Could not sign out: {e}"),
                        None => "No card to sign out on".to_string(),
                    };
                    if let Some(root) = &self.root {
                        self.romm_conf = crate::romm::read(root);
                    }
                    if let Some(romm) = &self.romm {
                        romm.forget();
                    }
                    (RommPage::Main { cursor }, Some(note))
                }
                (1, Action::GbaDown(Btn::A)) if self.romm_conf.server.is_empty() => (
                    RommPage::Main { cursor },
                    Some("Set the server first".into()),
                ),
                (1, Action::GbaDown(Btn::A)) => {
                    if let Some(romm) = &self.romm {
                        romm.pair(&self.romm_conf.server, &self.hostname);
                    }
                    (RommPage::SignIn, None)
                }
                (2, Action::GbaDown(Btn::A | Btn::Left | Btn::Right)) => {
                    let Some(root) = self.root.clone() else {
                        return;
                    };
                    let mut conf = crate::romm::read(&root);
                    conf.art = match conf.art {
                        crate::romm::Source::Unslot => crate::romm::Source::Romm,
                        crate::romm::Source::Romm => crate::romm::Source::Unslot,
                    };
                    let note = crate::romm::write(&root, &conf)
                        .err()
                        .map(|e| format!("Could not save the choice: {e}"));
                    self.romm_conf = conf;
                    (RommPage::Main { cursor }, note)
                }
                (3 | 4, Action::GbaDown(Btn::A)) if !self.romm_conf.signed_in() => {
                    (RommPage::Main { cursor }, Some("Sign in first".into()))
                }
                (3, Action::GbaDown(Btn::A | Btn::Left | Btn::Right)) => {
                    (RommPage::Main { cursor }, self.toggle_romm_saves())
                }
                (3, Action::GbaDown(Btn::X)) if self.romm_conf.syncs_saves() => {
                    self.romm_sync_due = true;
                    (RommPage::Main { cursor }, None)
                }
                (4, Action::GbaDown(Btn::A)) => {
                    if let Some(romm) = &self.romm {
                        romm.list_shelves();
                    }
                    (RommPage::Library { cursor: 0 }, None)
                }
                _ => return,
            },
            RommPage::SignIn if back => {
                if let Some(romm) = &self.romm {
                    romm.stop_pairing();
                }
                (RommPage::Main { cursor: 1 }, None)
            }
            RommPage::SignIn => return,
            RommPage::Library { .. } if back => (RommPage::Main { cursor: 4 }, None),
            RommPage::Library { cursor } => match action {
                _ if shelves.is_empty() => return,
                Action::GbaDown(Btn::A) => {
                    let cursor = cursor.min(shelves.len() - 1);
                    if let Some(romm) = &self.romm {
                        romm.list_games(shelves[cursor].clone());
                    }
                    (
                        RommPage::Games {
                            shelf: cursor,
                            cursor: 0,
                        },
                        None,
                    )
                }
                _ => match step(cursor, shelves.len()) {
                    Some(cursor) => (RommPage::Library { cursor }, None),
                    None => return,
                },
            },
            RommPage::Games { shelf, .. } if back => (RommPage::Library { cursor: shelf }, None),
            RommPage::Games { shelf, cursor } => {
                let games = self.romm_games(shelf);
                match action {
                    _ if games.is_empty() => return,
                    Action::GbaDown(Btn::A) => {
                        let game = &games[cursor.min(games.len() - 1)];
                        let note = match () {
                            _ if self.romm_on_card.contains(&game.id) => {
                                Some(format!("{} is on the card already", game.name))
                            }
                            _ if self.romm_view.getting.is_some() => {
                                Some("Wait for the last game to come".into())
                            }
                            _ => {
                                if let Some(romm) = &self.romm {
                                    romm.get(game.clone());
                                }
                                None
                            }
                        };
                        (RommPage::Games { shelf, cursor }, note)
                    }
                    Action::GbaDown(Btn::L1 | Btn::R1) => {
                        let n = games.len();
                        let jump = 10.min(n);
                        let cursor = match action {
                            Action::GbaDown(Btn::L1) => cursor.saturating_sub(jump),
                            _ => (cursor + jump).min(n - 1),
                        };
                        (RommPage::Games { shelf, cursor }, None)
                    }
                    _ => match step(cursor, games.len()) {
                        Some(cursor) => (RommPage::Games { shelf, cursor }, None),
                        None => return,
                    },
                }
            }
        };
        self.phase = Phase::Romm { page, note };
    }

    /// Turns syncing saves with RomM on or off. Syncthing goes off as it comes on, as the two
    /// would both change the same saves. A note to show, if any.
    fn toggle_romm_saves(&mut self) -> Option<String> {
        let root = self.root.clone()?;
        let mut conf = crate::romm::read(&root);
        if !conf.saves && conf.device.is_empty() {
            return Some("Sign in again for RomM to know this device".into());
        }
        conf.saves = !conf.saves;
        if let Err(e) = crate::romm::write(&root, &conf) {
            return Some(format!("Could not save the choice: {e}"));
        }
        self.romm_conf = conf;
        if !self.romm_conf.saves {
            return None;
        }
        self.romm_sync_due = true;
        if !self.state.syncthing {
            return None;
        }
        self.state.syncthing = false;
        self.services_changed();
        Some("Syncthing is off now: it and RomM would both change saves".into())
    }

    /// Turns syncing saves with RomM off, as Syncthing comes on. A note to show, if it was on.
    fn stop_romm_saves(&mut self) -> Option<String> {
        let root = self.root.clone()?;
        let mut conf = crate::romm::read(&root);
        if !conf.saves {
            return None;
        }
        conf.saves = false;
        let saved = crate::romm::write(&root, &conf);
        self.romm_conf = conf;
        Some(match saved {
            Ok(()) => {
                "RomM's save sync is off now: it and Syncthing would both change saves".into()
            }
            Err(e) => format!("Could not turn RomM's save sync off: {e}"),
        })
    }

    /// The games of the library's system `shelf`, once they have come.
    fn romm_games(&self, shelf: usize) -> Vec<crate::romm::Game> {
        let id = self
            .romm_view
            .shelves
            .as_ref()
            .and_then(|s| s.get(shelf))
            .map(|s| s.id);
        match &self.romm_view.games {
            Some((of, games)) if Some(*of) == id => games.clone(),
            _ => Vec::new(),
        }
    }

    /// What the RomM worker last came to, or what it is busy with, for a page's status.
    fn romm_status(&self, note: Option<&str>) -> Option<String> {
        let v = &self.romm_view;
        if let Some((game, part)) = &v.getting {
            let have = std::fs::metadata(part).map(|m| m.len()).unwrap_or(0);
            return Some(match (game.multi, game.size) {
                (false, size) if size > 0 => {
                    format!("Fetching {} ({}%)", game.name, (have * 100 / size).min(99))
                }
                _ => format!("Fetching {}", game.name),
            });
        }
        v.busy
            .clone()
            .or_else(|| note.map(str::to_string))
            .or_else(|| v.error.clone())
            .or_else(|| v.note.clone())
    }

    fn romm_page(&self, page: RommPage, note: Option<&str>) -> ListPage {
        let row = |label: &str, detail: String| ListRow {
            label: label.into(),
            detail,
            bars: None,
            icon: None,
        };
        let conf = &self.romm_conf;
        let (title, rows, cursor, status, action) = match page {
            RommPage::SignIn => return self.romm_page(RommPage::Main { cursor: 1 }, note),
            RommPage::Main { cursor } => {
                let rows = vec![
                    row(
                        "Server",
                        match conf.server.is_empty() {
                            true => "Not set".into(),
                            false => crate::romm::host(&conf.server).into(),
                        },
                    ),
                    row(
                        "Account",
                        match (conf.signed_in(), conf.user.is_empty()) {
                            (true, false) => conf.user.clone(),
                            (true, true) => "Signed in".into(),
                            (false, _) => "Sign in".into(),
                        },
                    ),
                    row(
                        "Game Art",
                        match conf.art {
                            crate::romm::Source::Unslot => "unslot".into(),
                            crate::romm::Source::Romm => "RomM".into(),
                        },
                    ),
                    row(
                        "Save Sync",
                        match conf.saves && conf.signed_in() {
                            true => "On".into(),
                            false => "Off".into(),
                        },
                    ),
                    row("Library", String::new()),
                ];
                let status = self
                    .romm_status(note)
                    .unwrap_or_else(|| match conf.signed_in() {
                        true => "Fetch games and their art from your RomM server".into(),
                        false => "Sign in to a RomM server to fetch its games".into(),
                    });
                let action = match cursor {
                    0 => Some("Change"),
                    1 if conf.signed_in() => Some("Sign Out"),
                    1 => Some("Sign In"),
                    2 | 3 => Some("Change"),
                    _ => conf.signed_in().then_some("Open"),
                };
                if cursor == 3 && conf.syncs_saves() {
                    let mut legends = with_action(action);
                    legends.push(Legend::new(ButtonLegend::X, "Sync Now"));
                    return ListPage {
                        title: "RomM".into(),
                        status,
                        cursor,
                        rows,
                        legends,
                    };
                }
                ("RomM".to_string(), rows, cursor, status, action)
            }
            RommPage::Library { cursor } => {
                let shelves = self.romm_view.shelves.as_deref().unwrap_or_default();
                let rows: Vec<ListRow> = shelves
                    .iter()
                    .map(|s| {
                        let games = if s.count == 1 { "game" } else { "games" };
                        row(&s.name, format!("{} {games}", s.count))
                    })
                    .collect();
                let status = self
                    .romm_status(note)
                    .unwrap_or_else(|| match shelves.len() {
                        0 if self.romm_view.shelves.is_some() => {
                            "The library has no games unslot plays".into()
                        }
                        0 => "Looking through the library".into(),
                        n => format!("{n} systems in the library"),
                    });
                let action = (!rows.is_empty()).then_some("Open");
                ("RomM Library".to_string(), rows, cursor, status, action)
            }
            RommPage::Games { shelf, cursor } => {
                let games = self.romm_games(shelf);
                let rows: Vec<ListRow> = games
                    .iter()
                    .map(|g| {
                        let detail = match self.romm_on_card.contains(&g.id) {
                            true => "On card".into(),
                            false => size_label(g.size),
                        };
                        row(&g.name, detail)
                    })
                    .collect();
                let name = self
                    .romm_view
                    .shelves
                    .as_ref()
                    .and_then(|s| s.get(shelf))
                    .map_or("RomM", |s| s.name.as_str())
                    .to_string();
                let status = self
                    .romm_status(note)
                    .unwrap_or_else(|| format!("{} games", rows.len()));
                let action = games
                    .get(cursor.min(games.len().saturating_sub(1)))
                    .filter(|g| !self.romm_on_card.contains(&g.id))
                    .filter(|_| self.romm_view.getting.is_none())
                    .map(|_| "Fetch");
                (name, rows, cursor, status, action)
            }
        };
        ListPage {
            title,
            status,
            cursor: cursor.min(rows.len().saturating_sub(1)),
            rows,
            legends: with_action(action),
        }
    }

    fn romm_sign_in_page(&self) -> QrPage {
        let v = &self.romm_view;
        let (status, url) = match &v.pairing {
            Some(p) => (
                format!("Scan to approve, or enter {} in RomM", p.user_code),
                p.url.clone(),
            ),
            None => (
                self.romm_status(None)
                    .unwrap_or_else(|| "Asking RomM for a code".into()),
                String::new(),
            ),
        };
        QrPage {
            title: "Sign In to RomM".into(),
            status,
            url,
            legends: vec![back_legend()],
        }
    }

    pub fn playtime(&self) -> &PlaytimeStore {
        &self.playtime
    }

    pub fn retroshelf_conf(&self) -> &crate::retroshelf::Conf {
        &self.retroshelf_conf
    }

    pub fn retroshelf_view(&self) -> &RetroshelfView {
        &self.retroshelf_view
    }

    fn start_play_session(&mut self, stem: &str) {
        let Some(cart) = self.seated_cart().filter(|c| c.stem == stem).or_else(|| {
            self.all_carts
                .iter()
                .find(|c| c.stem == stem && c.platform == self.platform)
        }) else {
            return;
        };
        if matches!(cart.platform, Platform::Apps) {
            return;
        }
        self.active_play = Some(ActiveSession::start(
            cart.platform,
            cart.stem.clone(),
            cart.rom.clone(),
            crate::playtime::now_unix(),
        ));
    }

    fn tick_playtime(&mut self, dt: f32) {
        let playing = matches!(self.phase, Phase::Playing { .. })
            && self.in_game_menu.is_none()
            && self.game_menu.is_none()
            && !self.game_page_open()
            && !self.shutting_down();
        if !playing {
            return;
        }
        let Some(active) = &mut self.active_play else {
            return;
        };
        let Some(delta) = active.tick(dt) else {
            return;
        };
        let (platform, stem, rom) = (active.platform, active.stem.clone(), active.rom.clone());
        let root_ref = self.root.as_deref().unwrap_or_else(|| Path::new(""));
        self.playtime.record_checkpoint(
            platform,
            &stem,
            &rom,
            root_ref,
            delta,
            crate::playtime::now_unix(),
        );
        if let Some(root) = &self.root {
            if let Err(e) = self.playtime.write(root) {
                eprintln!("slot: playtime: {e}");
            }
        }
    }

    fn finish_play_session(&mut self) {
        let Some(active) = self.active_play.take() else {
            return;
        };
        let (platform, stem, rom, started_at) = (
            active.platform,
            active.stem.clone(),
            active.rom.clone(),
            active.started_at,
        );
        let (total, delta) = active.finish();
        if total == 0 {
            return;
        }
        let root_ref = self.root.as_deref().unwrap_or_else(|| Path::new(""));
        let queued = self.playtime.finish_session(
            platform,
            &stem,
            &rom,
            root_ref,
            total,
            delta,
            started_at,
            crate::playtime::now_unix(),
        );
        if let Some(root) = &self.root {
            if let Err(e) = self.playtime.write(root) {
                eprintln!("slot: playtime: {e}");
            }
        }
        if queued {
            self.retroshelf_sync_due = true;
        }
    }

    fn open_playtime(&mut self, cursor: usize, sort: PlaytimeSort) {
        self.make_playtime_icons(cursor, sort);
        self.phase = Phase::Playtime { cursor, sort };
    }

    /// Makes the cart, card or disc pictures for the Playtime rows currently in view.
    fn make_playtime_icons(&mut self, cursor: usize, sort: PlaytimeSort) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let ranked = self.playtime.ranked(sort);
        if ranked.is_empty() {
            return;
        }
        let cursor = cursor.min(ranked.len() - 1);
        let page = slot_ui::PlaytimePage {
            rows: vec![slot_ui::PlaytimeRow::default(); ranked.len()],
            cursor,
            ..slot_ui::PlaytimePage::default()
        };
        let first = page.first_shown();
        let wanted: Vec<(Platform, String)> = ranked
            .iter()
            .skip(first)
            .take(slot_ui::PLAYTIME_ROWS)
            .filter_map(|g| {
                let platform = crate::playtime::platform_from_dir(&g.platform)?;
                let key = (platform, g.stem.clone());
                (!self.search_icons.contains_key(&key)).then_some(key)
            })
            .collect();
        for key in wanted {
            let Some(cart) = self
                .all_carts
                .iter()
                .find(|c| c.platform == key.0 && c.stem == key.1)
            else {
                continue;
            };
            let face = crate::label_cache::face(&root, cart);
            self.search_icons.insert(key, ListIcon::of(&face));
        }
    }

    fn playtime_input(&mut self, cursor: usize, sort: PlaytimeSort, action: Action) {
        if matches!(action, Action::GbaDown(Btn::B) | Action::QuickMenu) {
            self.phase = Phase::QuickMenu {
                row: QuickRow::Playtime,
            };
            return;
        }
        if action == Action::GbaDown(Btn::X) {
            self.phase = Phase::Retroshelf {
                page: RetroshelfPage::Main { cursor: 0 },
                note: None,
            };
            return;
        }
        if action == Action::GbaDown(Btn::Y) {
            self.open_playtime(0, sort.next());
            return;
        }
        let ranked = self.playtime.ranked(sort);
        let n = ranked.len();
        if n == 0 {
            return;
        }
        let cursor = cursor.min(n - 1);
        let next = match action {
            Action::GbaDown(Btn::Up) => (cursor + n - 1) % n,
            Action::GbaDown(Btn::Down) => (cursor + 1) % n,
            Action::GbaDown(Btn::L1) => cursor.saturating_sub(6),
            Action::GbaDown(Btn::R1) => (cursor + 6).min(n - 1),
            Action::GbaDown(Btn::A) => {
                let g = ranked[cursor];
                if let Some(platform) = crate::playtime::platform_from_dir(&g.platform) {
                    let stem = g.stem.clone();
                    self.go_to_game(&(platform, stem));
                }
                return;
            }
            _ => return,
        };
        self.open_playtime(next, sort);
    }

    fn playtime_page(&self, cursor: usize, sort: PlaytimeSort) -> slot_ui::PlaytimePage {
        let off = self.wall_offset_secs();
        let now = crate::playtime::now_unix() + off;
        let ranked = self.playtime.ranked(sort);
        let max_secs = ranked
            .iter()
            .map(|g| g.total_secs)
            .max()
            .unwrap_or(1)
            .max(1);
        let rows: Vec<slot_ui::PlaytimeRow> = ranked
            .iter()
            .map(|g| {
                let platform = crate::playtime::platform_from_dir(&g.platform);
                let system = platform
                    .map_or(g.platform.as_str(), |p| p.dir_name())
                    .to_string();
                let name = platform
                    .and_then(|p| {
                        self.all_carts
                            .iter()
                            .find(|c| c.platform == p && c.stem == g.stem)
                    })
                    .map(slot_ui::label_text)
                    .unwrap_or_else(|| g.stem.clone());
                let plays = match g.sessions {
                    0 => String::new(),
                    1 => "1 play".into(),
                    n => format!("{n} plays"),
                };
                let when = crate::playtime::format_last_played(
                    g.last_played + off * i64::from(g.last_played > 0),
                    now,
                );
                let detail = match (plays.is_empty(), when.is_empty()) {
                    (false, false) => format!("{plays} · {when}"),
                    (false, true) => plays,
                    (true, false) => when,
                    (true, true) => String::new(),
                };
                let icon =
                    platform.and_then(|p| self.search_icons.get(&(p, g.stem.clone())).cloned());
                slot_ui::PlaytimeRow {
                    system,
                    name,
                    duration: crate::playtime::format_duration(g.total_secs),
                    detail,
                    share: g.total_secs as f32 / max_secs as f32,
                    icon,
                }
            })
            .collect();
        let total = self.playtime.total_secs();
        let n_games = rows.len();
        let n_sess = self.playtime.total_sessions();
        let summary = if n_games == 0 {
            "0m · 0 games".into()
        } else {
            let g_word = if n_games == 1 { "game" } else { "games" };
            let p_word = if n_sess == 1 { "play" } else { "plays" };
            format!(
                "Total {} · {n_games} {g_word} · {n_sess} {p_word}",
                crate::playtime::format_duration(total)
            )
        };
        let pending = self.playtime.pending_count();
        let sync_badge = if self.retroshelf_conf.linked() {
            if self.retroshelf_view.busy.is_some() {
                "RetroShelf · Syncing".into()
            } else if pending > 0 {
                format!("RetroShelf · {pending} pending")
            } else {
                "RetroShelf · Synced".into()
            }
        } else {
            String::new()
        };
        let status = self.retroshelf_status(None).unwrap_or_else(|| {
            if self.retroshelf_conf.linked() {
                "Synced with RetroShelf".into()
            } else {
                "Tracked locally".into()
            }
        });
        let mut legends = vec![back_legend()];
        if !rows.is_empty() {
            legends.push(Legend::new(ButtonLegend::A, "Go to Game"));
        }
        if rows.len() > 1 {
            legends.push(Legend::new(ButtonLegend::Y, "Sort"));
        }
        legends.push(Legend::new(ButtonLegend::X, "RetroShelf"));
        slot_ui::PlaytimePage {
            sort: sort.label().into(),
            summary,
            sync_badge,
            cursor: cursor.min(rows.len().saturating_sub(1)),
            rows,
            status,
            legends,
        }
    }

    fn retroshelf_status(&self, note: Option<&str>) -> Option<String> {
        let v = &self.retroshelf_view;
        v.busy
            .clone()
            .or_else(|| note.map(str::to_string))
            .or_else(|| v.error.clone())
            .or_else(|| v.note.clone())
    }

    fn retroshelf_input(&mut self, page: RetroshelfPage, action: Action) {
        let back = matches!(action, Action::GbaDown(Btn::B) | Action::QuickMenu);
        let (page, note) = match page {
            RetroshelfPage::Main { .. } if back => {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::Retroshelf,
                };
                return;
            }
            RetroshelfPage::Main { cursor } => match (cursor, action) {
                (_, Action::GbaDown(Btn::Up)) => (
                    RetroshelfPage::Main {
                        cursor: (cursor + 2) % 3,
                    },
                    None,
                ),
                (_, Action::GbaDown(Btn::Down)) => (
                    RetroshelfPage::Main {
                        cursor: (cursor + 1) % 3,
                    },
                    None,
                ),
                (0, Action::GbaDown(Btn::A)) if self.retroshelf_conf.linked() => {
                    let note = match self.root.as_deref().map(crate::retroshelf::sign_out) {
                        Some(Ok(())) => "Unlinked from RetroShelf".to_string(),
                        Some(Err(e)) => format!("Could not unlink: {e}"),
                        None => "No card to unlink on".to_string(),
                    };
                    if let Some(root) = &self.root {
                        self.retroshelf_conf = crate::retroshelf::read(root);
                    }
                    if let Some(rs) = &self.retroshelf {
                        rs.forget();
                    }
                    (RetroshelfPage::Main { cursor }, Some(note))
                }
                (0, Action::GbaDown(Btn::A)) => {
                    if let Some(rs) = &self.retroshelf {
                        rs.pair(&self.hostname);
                    }
                    (RetroshelfPage::SignIn, None)
                }
                (1, Action::GbaDown(Btn::A)) if !self.retroshelf_conf.linked() => (
                    RetroshelfPage::Main { cursor },
                    Some("Link your RetroShelf account first".into()),
                ),
                (1, Action::GbaDown(Btn::A)) => {
                    if let Some(rs) = &self.retroshelf {
                        rs.sync();
                    }
                    (RetroshelfPage::Main { cursor }, None)
                }
                (2, Action::GbaDown(Btn::A)) => {
                    self.open_playtime(0, PlaytimeSort::MostPlayed);
                    return;
                }
                _ => return,
            },
            RetroshelfPage::SignIn if back => {
                if let Some(rs) = &self.retroshelf {
                    rs.stop_pairing();
                }
                (RetroshelfPage::Main { cursor: 0 }, None)
            }
            RetroshelfPage::SignIn => return,
        };
        self.phase = Phase::Retroshelf { page, note };
    }

    fn retroshelf_page(&self, page: RetroshelfPage, note: Option<&str>) -> ListPage {
        let row = |label: &str, detail: String| ListRow {
            label: label.into(),
            detail,
            bars: None,
            icon: None,
        };
        let cursor = match page {
            RetroshelfPage::Main { cursor } => cursor.min(2),
            RetroshelfPage::SignIn => 0,
        };
        let linked = self.retroshelf_conf.linked();
        let pending = self.playtime.pending_count();
        let total = self.playtime.total_secs();
        let n_games = self.playtime.ranked(PlaytimeSort::MostPlayed).len();
        let playtime_detail = if n_games == 0 {
            "No games yet".into()
        } else {
            let word = if n_games == 1 { "game" } else { "games" };
            format!(
                "{} · {n_games} {word}",
                crate::playtime::format_duration(total)
            )
        };
        let rows = vec![
            row(
                "Account",
                if linked {
                    "Linked".into()
                } else {
                    "Not linked".into()
                },
            ),
            row(
                "Sync Playtime",
                if !linked {
                    "Link first".into()
                } else if pending == 0 {
                    "Up to date".into()
                } else {
                    format!("{pending} pending")
                },
            ),
            row("Playtime", playtime_detail),
        ];
        let status = self.retroshelf_status(note).unwrap_or_else(|| {
            if linked {
                if !self.retroshelf_conf.last_note.is_empty() {
                    self.retroshelf_conf.last_note.clone()
                } else {
                    "Play sessions sync automatically when online".into()
                }
            } else {
                "Link your device at retroshelf.org/link to sync playtime".into()
            }
        });
        let action = match cursor {
            0 if linked => Some("Unlink"),
            0 => Some("Link"),
            1 if linked => Some("Sync"),
            1 => None,
            _ => Some("Open"),
        };
        ListPage {
            title: "RetroShelf".into(),
            status,
            cursor,
            rows,
            legends: with_action(action),
        }
    }

    fn retroshelf_sign_in_page(&self) -> QrPage {
        let v = &self.retroshelf_view;
        let (status, url) = match &v.pairing {
            Some(p) => (
                format!(
                    "Scan to link, or enter {} at retroshelf.org/link",
                    p.user_code
                ),
                p.url.clone(),
            ),
            None => (
                self.retroshelf_status(None)
                    .unwrap_or_else(|| "Asking RetroShelf for a code".into()),
                String::new(),
            ),
        };
        QrPage {
            title: "Link RetroShelf".into(),
            status,
            url,
            legends: vec![back_legend()],
        }
    }

    fn with_updates(&self, f: impl FnOnce(&Updates)) {
        if let Some(updates) = &self.updates {
            f(updates);
        }
    }

    pub fn updates_view(&self) -> &UpdatesView {
        &self.updates_view
    }

    fn updates_input(&mut self, cursor: usize, action: Action) {
        if matches!(self.updates_view.ask, Some(Ask::Custom(..) | Ask::Official)) {
            return self.answer_server(action);
        }
        let parts = self.updates_view.parts();
        // The last row is the server's.
        let n = parts.len() + 1;
        let cursor = cursor.min(n - 1);
        let cursor = match action {
            Action::GbaDown(Btn::Up) => (cursor + n - 1) % n,
            Action::GbaDown(Btn::Down) => (cursor + 1) % n,
            Action::GbaDown(Btn::Y) => {
                self.with_updates(Updates::check);
                cursor
            }
            Action::GbaDown(Btn::X) => {
                let notes = parts.get(cursor).and_then(|p| self.release_notes_of(*p));
                if let Some((version, notes)) = notes {
                    self.open_notes(&format!("What's new in {version}"), &notes);
                }
                cursor
            }
            Action::GbaDown(Btn::A) if cursor == parts.len() => {
                if self.server_settled() {
                    match &self.updates_view.server {
                        Some(_) => self.with_updates(|u| u.ask(Some(Ask::Official))),
                        None => {
                            self.phase = Phase::Keyboard {
                                keys: Keyboard::new(
                                    KeyLayout::Host,
                                    "Custom Update Server",
                                    Some("owner/repo, or an https:// link to a repo with releases"),
                                    "",
                                ),
                                typing: Typing::UpdateServer,
                                cursor,
                            };
                            return;
                        }
                    }
                }
                cursor
            }
            Action::GbaDown(Btn::A) => {
                let part = parts[cursor];
                match self.updates_view.track(part).map(|t| &t.stage) {
                    Some(Stage::Available(_)) => self.with_updates(|u| u.download(part)),
                    // BaseOS puts what was downloaded in as the device starts again.
                    Some(Stage::Ready(_)) => self.begin_restart(),
                    Some(Stage::Checking | Stage::Downloading(..) | Stage::Verifying(_)) => {}
                    _ => self.with_updates(Updates::check),
                }
                cursor
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.with_updates(|u| u.ask(None));
                self.phase = Phase::QuickMenu {
                    row: QuickRow::Updates,
                };
                return;
            }
            _ => return,
        };
        self.phase = Phase::Updates { cursor };
    }

    /// Whether the update server can be changed: nothing is being looked for or fetched.
    fn server_settled(&self) -> bool {
        let v = &self.updates_view;
        v.ask.is_none()
            && !v
                .parts()
                .into_iter()
                .filter_map(|p| v.track(p))
                .any(|t| t.stage == Stage::Checking || t.stage.fetching())
    }

    /// X changes the update server and not A, which opened the question.
    fn answer_server(&mut self, action: Action) {
        let server = match &self.updates_view.ask {
            Some(Ask::Custom(server, _)) => Some(server.clone()),
            _ => None,
        };
        match action {
            Action::GbaDown(Btn::X) => self.with_updates(|u| u.use_server(server)),
            Action::GbaDown(Btn::B) | Action::QuickMenu => self.with_updates(|u| u.ask(None)),
            _ => {}
        }
    }

    /// What changing the update server means, before it is changed.
    fn server_warning(&self) -> Option<TextPage> {
        let (title, text, yes) = match self.updates_view.ask.as_ref()? {
            Ask::Trying(_) => return None,
            Ask::Custom(server, version) => (
                "Use a Custom Server?",
                format!(
                    "{} has unslot {version}.\n\nunslot does not check builds from there. Only use \
                     a server you trust: its builds can do anything on this handheld.\n\nGoing \
                     back to official updates later could break. An official release may not read \
                     saves and settings a custom build changed, so back up the card first.",
                    server.label()
                ),
                "Use This Server",
            ),
            Ask::Official => (
                "Restore Official Updates?",
                "Updates will come from unslot's own releases again. If a custom build is \
                 installed, the latest official release is offered in its place, even if it is an \
                 older version.\n\nThis could break. An official release may not read saves and \
                 settings a custom build changed, so back up the card first."
                    .to_string(),
                "Restore Official",
            ),
        };
        Some(TextPage {
            title: title.into(),
            status: String::new(),
            lines: slot_ui::wrap_text(&text),
            legends: vec![
                Legend::new(ButtonLegend::B, "Cancel"),
                Legend::new(ButtonLegend::X, yes),
            ],
        })
    }

    /// The release found for `part`, if it is a newer one that came with notes.
    fn release_notes_of(&self, part: Part) -> Option<(String, String)> {
        let track = self.updates_view.track(part)?;
        match (&track.stage, &track.notes) {
            (Stage::Available(v) | Stage::Ready(v), Some(notes)) => {
                Some((v.clone(), notes.clone()))
            }
            _ => None,
        }
    }

    fn updates_page(&self, cursor: usize) -> ListPage {
        let v = &self.updates_view;
        let detail = |t: &Track| match &t.stage {
            Stage::Unchecked => t.current.clone().unwrap_or_else(|| "Unknown".into()),
            Stage::Checking => "Checking".into(),
            Stage::UpToDate => "Up to date".into(),
            Stage::Available(version) => format!("{version} available"),
            Stage::Downloading(_, pct) => format!("{pct}%"),
            // The throbber beside it says it is still going (see `draw_update_throbber`).
            Stage::Verifying(_) => "Verifying".into(),
            Stage::Ready(_) => "Ready to install".into(),
        };
        let parts = v.parts();
        let mut rows: Vec<ListRow> = parts
            .iter()
            .filter_map(|p| v.track(*p).map(|t| (p, t)))
            .map(|(p, t)| ListRow {
                label: p.name().into(),
                detail: detail(t),
                bars: None,
                icon: None,
            })
            .collect();
        rows.push(ListRow {
            label: "Update Server".into(),
            detail: match v.server {
                Some(_) => "Custom".into(),
                None => "Official".into(),
            },
            ..ListRow::default()
        });
        let cursor = cursor.min(parts.len());
        let on_server = cursor == parts.len();
        let stages: Vec<(Part, &Stage)> = parts
            .iter()
            .filter_map(|p| v.track(*p).map(|t| (*p, &t.stage)))
            .collect();
        let fetching = stages.iter().find_map(|(p, s)| match s {
            Stage::Downloading(version, _) => {
                Some(format!("Downloading {} {version}...", p.name()))
            }
            Stage::Verifying(version) => Some(format!("Verifying {} {version}...", p.name())),
            _ => None,
        });
        let status = match () {
            _ if fetching.is_some() => fetching.unwrap_or_default(),
            _ if matches!(v.ask, Some(Ask::Trying(_))) => "Looking for a release there...".into(),
            _ if v.error.is_some() => v.error.clone().unwrap_or_default(),
            _ if on_server => match &v.server {
                Some(server) => format!("unslot updates come from {}", server.label()),
                None => "Updates come from unslot's own releases".into(),
            },
            _ if stages.iter().any(|(_, s)| matches!(s, Stage::Ready(_))) => {
                "Installs when the device restarts. Keep the power connected".into()
            }
            _ if stages.iter().any(|(_, s)| **s == Stage::Checking) => {
                "Checking for updates...".into()
            }
            _ => parts
                .iter()
                .filter_map(|p| {
                    let t = v.track(*p)?;
                    Some(format!(
                        "{} {}",
                        p.name(),
                        t.current.as_deref().unwrap_or("(own build)")
                    ))
                })
                .collect::<Vec<_>>()
                .join("   "),
        };
        let picked = parts.get(cursor).and_then(|p| v.track(*p));
        let mut legends = vec![back_legend()];
        let notes = parts
            .get(cursor)
            .is_some_and(|p| self.release_notes_of(*p).is_some());
        if notes {
            legends.push(Legend::new(ButtonLegend::X, "What's New"));
        }
        match picked.map(|t| &t.stage) {
            None if !self.server_settled() => {}
            None => legends.push(Legend::new(
                ButtonLegend::A,
                match v.server {
                    Some(_) => "Restore Official",
                    None => "Use a Custom Server",
                },
            )),
            Some(Stage::Checking | Stage::Downloading(..) | Stage::Verifying(_)) => {}
            Some(Stage::Available(version)) => {
                legends.push(Legend::new(ButtonLegend::Y, "Check Again"));
                let back = v.going_back && parts.get(cursor) == Some(&Part::Unslot);
                let verb = if back { "Go Back to" } else { "Download" };
                legends.push(Legend::new(ButtonLegend::A, &format!("{verb} {version}")));
            }
            Some(Stage::Ready(_)) => {
                legends.push(Legend::new(ButtonLegend::Y, "Check Again"));
                legends.push(Legend::new(ButtonLegend::A, "Restart to Install"));
            }
            _ => legends.push(Legend::new(ButtonLegend::A, "Check for Updates")),
        }
        ListPage {
            title: "Updates".into(),
            status,
            cursor,
            rows,
            legends,
        }
    }

    fn with_cores(&self, f: impl FnOnce(&CoreDownloads)) {
        if let Some(cores) = &self.core_downloads {
            f(cores);
        }
    }

    fn core_downloads_input(&mut self, cursor: usize, action: Action) {
        let cores = downloadable_cores();
        let custom = self
            .root
            .as_deref()
            .map(slot_store::read_custom_cores)
            .unwrap_or_default();
        let add_idx = cores.len() + custom.len();
        let n = add_idx + 1;
        let cursor = cursor.min(n - 1);
        let open_github = |app: &mut Self, cur: usize| {
            app.phase = Phase::Keyboard {
                keys: Keyboard::new(
                    KeyLayout::General,
                    "Add Core from GitHub",
                    Some("Enter owner/repo or GitHub release URL"),
                    "",
                ),
                typing: Typing::CustomCoreRepo,
                cursor: cur,
            };
        };
        match action {
            Action::GbaDown(Btn::Up) => {
                self.phase = Phase::CoreDownloads {
                    cursor: (cursor + n - 1) % n,
                };
            }
            Action::GbaDown(Btn::Down) => {
                self.phase = Phase::CoreDownloads {
                    cursor: (cursor + 1) % n,
                };
            }
            Action::GbaDown(Btn::Y) if self.custom_core_rx.is_none() => {
                open_github(self, cursor);
            }
            Action::GbaDown(Btn::A) if cursor == add_idx && self.custom_core_rx.is_none() => {
                open_github(self, cursor);
            }
            Action::GbaDown(Btn::A) if cursor < cores.len() => {
                let core = cores[cursor];
                let v = &self.cores_view;
                let (pending, installed) = (v.pending(core), v.installed(core));
                let wanted = !pending && (!installed || v.outdated(core));
                if wanted {
                    self.custom_core_note = None;
                    self.with_cores(|c| c.download(core));
                }
                self.phase = Phase::CoreDownloads { cursor };
            }
            Action::GbaDown(Btn::X) if cursor < cores.len() => {
                let core = cores[cursor];
                if self.cores_view.installed(core) && !self.cores_view.pending(core) {
                    self.custom_core_note = None;
                    self.with_cores(|c| c.remove(core));
                }
                self.phase = Phase::CoreDownloads { cursor };
            }
            Action::GbaDown(Btn::X) if cursor >= cores.len() && cursor < add_idx => {
                let c = &custom[cursor - cores.len()];
                if let Some(root) = self.root.clone() {
                    let _ = slot_store::remove_custom_core(&root, &c.id);
                    self.custom_core_note = Some(format!("Removed {}", c.name));
                }
                self.phase = Phase::CoreDownloads {
                    cursor: cursor.min(n.saturating_sub(2)),
                };
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::Cores,
                };
            }
            _ => {}
        }
    }

    fn core_downloads_page(&self, cursor: usize) -> ListPage {
        let v = &self.cores_view;
        let cores = downloadable_cores();
        let custom = self
            .root
            .as_deref()
            .map(slot_store::read_custom_cores)
            .unwrap_or_default();
        let add_idx = cores.len() + custom.len();
        let cursor = cursor.min(add_idx);
        let mut rows: Vec<ListRow> = cores
            .iter()
            .map(|&c| ListRow {
                label: c.text().into(),
                detail: core_state(v, c).unwrap_or_else(|| {
                    Platform::ALL
                        .into_iter()
                        .filter(|p| p.spec().cores.contains(&c))
                        .map(Platform::dir_name)
                        .collect::<Vec<_>>()
                        .join(", ")
                }),
                bars: None,
                icon: None,
            })
            .collect();
        for c in &custom {
            let plats: String = c
                .platforms
                .iter()
                .map(|p| p.dir_name())
                .collect::<Vec<_>>()
                .join(", ");
            rows.push(ListRow {
                label: format!("{} (Custom)", c.name),
                detail: if plats.is_empty() {
                    c.tag.clone().unwrap_or_else(|| "Custom".into())
                } else {
                    plats
                },
                bars: None,
                icon: None,
            });
        }
        rows.push(ListRow {
            label: "Add Core from GitHub...".into(),
            detail: if self.custom_core_rx.is_some() {
                "Checking...".into()
            } else {
                "URL or owner/repo".into()
            },
            bars: None,
            icon: None,
        });

        let status = if self.custom_core_rx.is_some() {
            "Validating GitHub release...".into()
        } else if let Some((c, _)) = v.downloading {
            format!("Downloading {}...", c.text())
        } else if let Some(note) = &self.custom_core_note {
            note.clone()
        } else if let Some(e) = &v.error {
            e.clone()
        } else if v.checking {
            "Checking for cores...".into()
        } else {
            let have = cores.iter().filter(|c| v.installed(**c)).count();
            if custom.is_empty() {
                format!("{have} of {} downloaded", cores.len())
            } else {
                format!(
                    "{have} of {} downloaded · {} custom",
                    cores.len(),
                    custom.len()
                )
            }
        };

        let mut legends = vec![back_legend()];
        if cursor < cores.len() {
            let core = cores[cursor];
            if v.installed(core) && !v.pending(core) {
                legends.push(Legend::new(ButtonLegend::X, "Remove"));
            }
            if !v.pending(core) && !v.installed(core) {
                legends.push(Legend::new(ButtonLegend::A, "Download"));
            } else if !v.pending(core) && v.outdated(core) {
                legends.push(Legend::new(ButtonLegend::A, "Update"));
            }
        } else if cursor < add_idx {
            legends.push(Legend::new(ButtonLegend::X, "Remove"));
        } else if self.custom_core_rx.is_none() {
            legends.push(Legend::new(ButtonLegend::A, "Add"));
        }
        if self.custom_core_rx.is_none() {
            legends.push(Legend::new(ButtonLegend::Y, "GitHub"));
        }
        ListPage {
            title: "Cores".into(),
            status,
            cursor,
            rows,
            legends,
        }
    }

    fn tailscale_login_input(&mut self, action: Action) {
        let back = Phase::Services {
            cursor: ServiceRow::Tailscale as usize,
            note: None,
        };
        match action {
            Action::GbaDown(Btn::X) => {
                self.state.tailscale = false;
                self.services_changed();
                self.phase = back;
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => self.phase = back,
            _ => {}
        }
    }

    fn upload_input(&mut self, action: Action) {
        if let Action::GbaDown(Btn::B) | Action::QuickMenu = action {
            self.upload = None;
            self.phase = Phase::QuickMenu {
                row: QuickRow::Upload,
            };
        }
    }

    /// Opens the app on the shelf at `at` on its own; B from it comes back to the shelf.
    fn open_app(&mut self, at: usize) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let Some(cart) = self.shelf().carts.get(at).cloned() else {
            return;
        };
        let canvas = Canvas::of(Layout::Native, self.panel);
        let size = (canvas.w as u32, canvas.h as u32);
        let (apps, done) = Apps::open(&root, &cart, &self.music, size);
        self.app_cart = cart.stem.clone();
        self.app_power = 0.0;
        self.play_held = None;
        self.apps = Some(apps);
        self.phase = Phase::Apps;
        self.apps_done(done);
    }

    fn apps_input(&mut self, action: Action) {
        if self.kiosk.active && action == Action::QuickMenu {
            self.apps = None;
            return self.open_kiosk_unlock();
        }
        if action == Action::Eject {
            return self.apps_done(AppDone::Leave);
        }
        let volume = self.output_volume();
        let Some(apps) = &mut self.apps else {
            return;
        };
        let done = apps.input(action, &mut self.music, volume);
        self.apps_done(done);
    }

    fn apps_done(&mut self, done: AppDone) {
        match done {
            AppDone::Stay => {}
            // The screen goes off with the app still in it, then the cart comes out.
            AppDone::Leave => {
                self.phase = Phase::AppEjecting {
                    cart: self.app_cart.clone(),
                    t: -EJECT_HOLD_S,
                };
            }
            AppDone::Port(script) => {
                eprintln!("slot: ports: starting {}", script.display());
                self.music = None;
                self.begin_reload();
            }
            AppDone::Type { title, text } => {
                self.phase = Phase::Keyboard {
                    keys: Keyboard::new(KeyLayout::General, &title, None, &text),
                    typing: Typing::AppName,
                    cursor: 0,
                };
            }
        }
    }

    /// Keeps the music at the device's volume, and quiet while a game or a video plays.
    fn tend_music(&mut self) {
        let volume = self.output_volume();
        if let Some(apps) = &mut self.apps {
            apps.tend(self.music.as_ref());
            apps.set_volume(volume);
        }
        let watching = self.apps.as_ref().is_some_and(Apps::watching);
        if let Some(music) = &self.music {
            music.set_volume(volume);
            music.set_held(
                watching || matches!(self.phase, Phase::Playing { .. } | Phase::Inserting { .. }),
            );
        }
    }

    /// Writes the time down every so often, and corrects a clock that was only put back at boot
    /// once DHCP has handed the Wi-Fi an address.
    fn tend_clock(&mut self) {
        let now = self.now();
        let online = self.wifi_view.ip.is_some();
        let Some(root) = self.root.as_deref() else {
            return;
        };
        let Some(power) = self.power.as_mut() else {
            return;
        };
        self.clock_keep.tick(root, power, now, online);
    }

    /// Writes the time down before slot stops being written to for a while, so a handheld that
    /// goes flat on the shelf loses the last few minutes of the clock rather than all of it.
    fn save_clock(&mut self) {
        let now = self.now();
        let Some(root) = self.root.as_deref() else {
            return;
        };
        let Some(secs) = self.power.as_ref().map(Power::now) else {
            return;
        };
        self.clock_keep.save(root, secs, now);
    }

    fn open_upload(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let note = match Upload::start(&root) {
            Ok(upload) => {
                self.upload = Some(upload);
                None
            }
            Err(e) => {
                eprintln!("slot: upload: {e}");
                Some("Could not open the page".to_string())
            }
        };
        self.phase = Phase::Upload { note };
    }

    /// The address of the page a phone opens, once the device has one on the Wi-Fi.
    pub fn upload_url(&self) -> Option<String> {
        let port = self.upload.as_ref()?.port;
        Some(format!("http://{}:{port}/", self.wifi_view.ip.as_deref()?))
    }

    /// Sets a wallpaper that has come in as the one shown, and puts a game on its shelf.
    fn take_uploads(&mut self) {
        let Some(upload) = &self.upload else {
            return;
        };
        let landed = upload.landed();
        for file in landed {
            let note = match file {
                Landed::BootLogo(name) => {
                    self.select_boot_logo(name);
                    "Changing the boot logo...".into()
                }
                Landed::Wallpaper(name) => {
                    let note = format!("{name} is the wallpaper now");
                    self.state.wallpaper = WallpaperPick::File(name);
                    self.persist();
                    note
                }
                Landed::Game(platform, name) => {
                    self.rescan();
                    format!("{name} is on the {} shelf", platform.name())
                }
                Landed::Bezel(platform, name)
                    if [".png", ".cfg"]
                        .iter()
                        .any(|x| name.to_lowercase().ends_with(x)) =>
                {
                    *self.bezel_pick(platform) = BezelPick::File(name.clone());
                    self.persist();
                    format!("{name} is the {} bezel now", platform.name())
                }
                Landed::Bezel(_, name) => format!("{name} is beside its bezel"),
                Landed::Core(name) => {
                    self.buzz(35, 0);
                    format!("{name} core installed")
                }
                // A port or an app's file may have landed where a shelf reads.
                Landed::File(path) => {
                    self.rescan();
                    let name = path.file_name().unwrap_or_default().to_string_lossy();
                    match path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
                        Some(dir) => format!("{name} is in {}", dir.display()),
                        None => format!("{name} is on the card"),
                    }
                }
            };
            if let Phase::Upload { note: at } = &mut self.phase {
                *at = Some(note);
            }
        }
    }

    fn syncthing_id_input(&mut self, action: Action) {
        if let Action::GbaDown(Btn::B) | Action::QuickMenu = action {
            self.phase = Phase::Services {
                cursor: ServiceRow::Syncthing as usize,
                note: None,
            };
        }
    }

    fn with_bluetooth(&self, f: impl FnOnce(&Bluetooth)) {
        if let Some(bluetooth) = &self.bluetooth {
            f(bluetooth);
        }
    }

    pub fn bt_view(&self) -> &BtView {
        &self.bt_view
    }

    fn devices_input(&mut self, cursor: usize, action: Action) {
        let devices = self.bt_view.devices.clone();
        let n = devices.len().max(1);
        let cursor = cursor.min(n - 1);
        let picked = devices.get(cursor);
        let cursor = match action {
            Action::GbaDown(Btn::Up) => (cursor + n - 1) % n,
            Action::GbaDown(Btn::Down) => (cursor + 1) % n,
            Action::GbaDown(Btn::Y) => {
                self.with_bluetooth(Bluetooth::search);
                cursor
            }
            Action::GbaDown(Btn::X) => {
                if let Some(d) = picked.filter(|d| d.paired) {
                    self.with_bluetooth(|b| b.forget(&d.mac));
                }
                cursor
            }
            Action::GbaDown(Btn::A) => {
                match picked {
                    Some(d) if d.connected => self.with_bluetooth(|b| b.disconnect(&d.mac)),
                    Some(d) if d.paired => self.with_bluetooth(|b| b.connect(&d.mac)),
                    Some(d) => self.with_bluetooth(|b| b.pair(&d.mac)),
                    None => self.with_bluetooth(Bluetooth::search),
                }
                cursor
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::BtDevices,
                };
                return;
            }
            _ => return,
        };
        self.phase = Phase::Devices { cursor };
    }

    fn devices_page(&self, cursor: usize) -> ListPage {
        let v = &self.bt_view;
        let rows: Vec<ListRow> = v
            .devices
            .iter()
            .map(|d| ListRow {
                label: d.name.clone(),
                detail: match (d.connected, d.paired) {
                    (true, _) => "Connected".into(),
                    (false, true) => "Paired".into(),
                    (false, false) => match d.kind {
                        crate::bluetooth::Kind::Controller => "Controller".into(),
                        crate::bluetooth::Kind::Audio => "Headphones".into(),
                        crate::bluetooth::Kind::Other => String::new(),
                    },
                },
                bars: None,
                icon: None,
            })
            .collect();
        let status = match (&v.busy, &v.error) {
            (BtBusy::Starting, _) => "Turning on Bluetooth...".to_string(),
            (BtBusy::Searching, _) => "Searching for devices...".to_string(),
            (BtBusy::Pairing(name), _) => format!("Pairing {name}..."),
            (BtBusy::Connecting(name), _) => format!("Connecting {name}..."),
            (BtBusy::Idle, Some(error)) => error.clone(),
            (BtBusy::Idle, None) if rows.is_empty() => {
                "Put a device in pairing mode, then press Y to search".to_string()
            }
            (BtBusy::Idle, None) => match v.devices.iter().filter(|d| d.connected).count() {
                0 => "Nothing connected".to_string(),
                1 => "1 device connected".to_string(),
                n => format!("{n} devices connected"),
            },
        };
        let picked = v.devices.get(cursor.min(v.devices.len().saturating_sub(1)));
        let mut legends = vec![back_legend(), Legend::new(ButtonLegend::Y, "Search")];
        if picked.is_some_and(|d| d.paired) {
            legends.push(Legend::new(ButtonLegend::X, "Forget"));
        }
        legends.push(Legend::new(
            ButtonLegend::A,
            match picked {
                Some(d) if d.connected => "Disconnect",
                Some(d) if d.paired => "Connect",
                Some(_) => "Pair",
                None => "Search",
            },
        ));
        ListPage {
            title: "Bluetooth".into(),
            status,
            cursor: cursor.min(rows.len().saturating_sub(1)),
            rows,
            legends,
        }
    }

    fn with_cast(&self, f: impl FnOnce(&Cast)) {
        if let Some(cast) = &self.cast {
            f(cast);
        }
    }

    fn cast_input(&mut self, cursor: usize, action: Action) {
        match self.cast_step(cursor, action) {
            Some(cursor) => self.phase = Phase::Casting { cursor },
            None => {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::Cast,
                }
            }
        }
    }

    /// Looks for the playing game's save backups, as its menu opens.
    fn refresh_save_backups(&mut self) {
        self.has_save_backups = match (&self.root, self.seated()) {
            (Some(root), Some(stem)) => {
                !crate::save_backups::list(root, self.platform, stem).is_empty()
            }
            _ => false,
        };
    }

    fn open_save_backups(&mut self) {
        let (Some(root), Some(stem)) = (&self.root, self.seated()) else {
            return self.refuse();
        };
        let entries = crate::save_backups::list(root, self.platform, stem);
        if entries.is_empty() {
            return self.refuse();
        }
        self.in_game_menu = None;
        self.save_backups = Some(crate::save_backups::Picker::new(entries));
    }

    fn save_backups_input(&mut self, action: Action) {
        use crate::save_backups::Step;
        let Some(picker) = &mut self.save_backups else {
            return;
        };
        match picker.input(action) {
            Step::Stay => {}
            Step::Close => {
                self.save_backups = None;
                self.in_game_menu = Some(QuickRow::SaveBackups);
            }
            Step::Restore(backup) => {
                self.save_backups = None;
                self.restore_save(&backup);
            }
        }
    }

    /// Puts a backup in as the save and has the session start the game again, so the core
    /// reads it: the running game would write its own save over it at the next flush.
    fn restore_save(&mut self, backup: &crate::save_backups::Backup) {
        self.settle_saves();
        let (Some(root), Some(stem)) = (&self.root, self.seated()) else {
            return self.refuse();
        };
        match crate::save_backups::restore(root, self.platform, self.core, stem, backup) {
            Ok(()) => {
                eprintln!(
                    "slot: save backup: {stem} restored from {}",
                    backup.path.display()
                );
                self.in_game_menu = None;
                self.restart_core = true;
            }
            Err(e) => {
                eprintln!("slot: save backup: {stem}: could not restore: {e}");
                self.refuse();
            }
        }
    }

    /// Whether a save was just put back, for the session to start the game again.
    pub fn take_restart_core(&mut self) -> bool {
        std::mem::take(&mut self.restart_core)
    }

    /// The TVs page over a game, which goes back to the game's menu.
    fn game_cast_input(&mut self, cursor: usize, action: Action) {
        self.game_cast = self.cast_step(cursor, action);
        if self.game_cast.is_none() {
            self.in_game_menu = Some(QuickRow::PlayCast);
        }
    }

    /// Works the TVs page: the cursor after `action`, or None to leave it.
    fn cast_step(&mut self, cursor: usize, action: Action) -> Option<usize> {
        let receivers = self.cast_view.receivers.clone();
        let n = receivers.len().max(1);
        let cursor = cursor.min(n - 1);
        Some(match action {
            Action::GbaDown(Btn::Up) => (cursor + n - 1) % n,
            Action::GbaDown(Btn::Down) => (cursor + 1) % n,
            Action::GbaDown(Btn::Y) => {
                self.with_cast(Cast::search);
                cursor
            }
            Action::GbaDown(Btn::A) => {
                match receivers.get(cursor) {
                    Some(r) if self.cast_view.casting.as_ref() == Some(&r.name) => {
                        self.with_cast(Cast::stop)
                    }
                    Some(r) => self.with_cast(|c| c.start(r)),
                    None => self.with_cast(Cast::search),
                }
                cursor
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => return None,
            _ => cursor,
        })
    }

    fn cast_page(&self, cursor: usize) -> ListPage {
        let v = &self.cast_view;
        let casting_to = |name: &String| v.casting.as_ref() == Some(name);
        let rows: Vec<ListRow> = v
            .receivers
            .iter()
            .map(|r| ListRow {
                label: r.name.clone(),
                detail: match casting_to(&r.name) {
                    true => "Casting".into(),
                    false => r.model.clone(),
                },
                bars: None,
                icon: None,
            })
            .collect();
        let status = match (&v.busy, &v.error, &v.casting) {
            (CastBusy::Searching, ..) => "Looking for TVs...".to_string(),
            (CastBusy::Connecting(name), ..) => format!("Connecting to {name}..."),
            (CastBusy::Idle, Some(error), _) => error.clone(),
            (CastBusy::Idle, None, Some(name)) => format!("Casting to {name}"),
            (CastBusy::Idle, None, None) if rows.is_empty() => {
                "No TVs found. Press Y to look again".to_string()
            }
            (CastBusy::Idle, None, None) => "Pick a TV to cast the screen to".to_string(),
        };
        let picked = v
            .receivers
            .get(cursor.min(v.receivers.len().saturating_sub(1)));
        let legends = vec![
            back_legend(),
            Legend::new(ButtonLegend::Y, "Search"),
            Legend::new(
                ButtonLegend::A,
                match picked {
                    Some(r) if casting_to(&r.name) => "Stop",
                    Some(_) => "Cast",
                    None => "Search",
                },
            ),
        ];
        ListPage {
            title: "Cast".into(),
            status,
            cursor: cursor.min(rows.len().saturating_sub(1)),
            rows,
            legends,
        }
    }

    fn with_wifi(&self, f: impl FnOnce(&Wifi)) {
        if let Some(wifi) = &self.wifi {
            f(wifi);
        }
    }

    /// Steps the radio aside for a link session, which needs wlan0 to itself.
    fn warm_radio(&mut self) {
        if self.state.wifi {
            self.with_wifi(Wifi::turn_off);
        }
        self.radio.ask(RadioJob::Warm);
    }

    /// Lets the link radio go and brings the Wi-Fi back if it was on.
    fn cool_radio(&mut self) {
        self.radio.ask(RadioJob::Cool);
        if self.state.wifi {
            self.with_wifi(Wifi::turn_on);
        }
    }

    pub fn wifi_view(&self) -> &WifiView {
        &self.wifi_view
    }

    /// Sets the Wi-Fi view directly, detaching any background radio thread; tests use this to
    /// stage intermediate states such as an associated link still waiting on DHCP.
    pub fn set_wifi_view(&mut self, view: WifiView) {
        self.wifi = None;
        self.wifi_view = view;
    }

    fn network_rows(&self) -> Vec<NetRow> {
        self.wifi_view
            .networks
            .iter()
            .cloned()
            .map(NetRow::Network)
            .chain([NetRow::Other])
            .collect()
    }

    fn networks_input(&mut self, cursor: usize, action: Action) {
        let rows = self.network_rows();
        let n = rows.len();
        let cursor = cursor.min(n - 1);
        let (cursor, note) = match action {
            Action::GbaDown(Btn::Up) => ((cursor + n - 1) % n, None),
            Action::GbaDown(Btn::Down) => ((cursor + 1) % n, None),
            Action::GbaDown(Btn::Y) => {
                self.with_wifi(Wifi::scan);
                (cursor, None)
            }
            Action::GbaDown(Btn::X) => {
                if let Some(NetRow::Network(net)) = rows.get(cursor) {
                    if net.saved {
                        self.with_wifi(|w| w.forget(&net.ssid));
                    }
                }
                (cursor, None)
            }
            Action::GbaDown(Btn::A) => match rows.get(cursor) {
                Some(NetRow::Other) => {
                    self.phase = Phase::Keyboard {
                        keys: Keyboard::new(KeyLayout::General, "Network Name", None, ""),
                        typing: Typing::HiddenName,
                        cursor,
                    };
                    return;
                }
                Some(NetRow::Network(net)) => match self.pick_network(net, cursor) {
                    Some(note) => (cursor, Some(note)),
                    None => return,
                },
                None => (cursor, None),
            },
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::WifiNetworks,
                };
                return;
            }
            _ => return,
        };
        self.phase = Phase::Networks { cursor, note };
    }

    /// Joins `net`, or opens the keyboard for its password. Some note when it cannot be joined.
    fn pick_network(&mut self, net: &Network, cursor: usize) -> Option<String> {
        if self.wifi_view.connected.as_deref() == Some(net.ssid.as_str()) {
            return Some(format!("Already connected to {}", net.ssid));
        }
        match (net.security, net.saved) {
            (Security::Unsupported, _) => {
                Some("Enterprise and WEP networks are not supported".into())
            }
            (Security::Open, _) | (_, true) => {
                self.with_wifi(|w| w.join(&net.ssid, None));
                Some(String::new())
            }
            (Security::Personal, false) => {
                self.phase = Phase::Keyboard {
                    keys: Keyboard::new(KeyLayout::General, "Password", Some(&net.ssid), ""),
                    typing: Typing::Password(net.ssid.clone()),
                    cursor,
                };
                None
            }
        }
    }

    fn refuse_keyboard(&mut self, why: &str) {
        if let Phase::Keyboard { keys, .. } = &mut self.phase {
            keys.refuse(why);
        }
    }

    fn keyboard_input(&mut self, action: Action) {
        let btn = match action {
            Action::GbaDown(b) => b,
            Action::QuickMenu => Btn::Menu,
            _ => return,
        };
        let Phase::Keyboard {
            keys,
            typing,
            cursor,
        } = &mut self.phase
        else {
            return;
        };
        if keys.help() {
            self.held_dir = None;
        }
        let outcome = keys.press(btn);
        if keys.help() {
            self.held_dir = None;
        }
        let (typing, cursor) = (typing.clone(), *cursor);
        match outcome {
            Typed::Nothing | Typed::Changed | Typed::Help => {}
            Typed::Cancelled => {
                self.held_dir = None;
                self.phase = match typing {
                    Typing::Hostname => Phase::QuickMenu {
                        row: QuickRow::Hostname,
                    },
                    Typing::Search { again: true } => Phase::Search { cursor },
                    Typing::Search { again: false } => Phase::Shelf,
                    Typing::RootPassword { .. } => Phase::Services { cursor, note: None },
                    Typing::SsUser | Typing::SsPassword(_) => Phase::GameArt { cursor, note: None },
                    Typing::RaUser | Typing::RaPassword(_) => Phase::QuickMenu {
                        row: QuickRow::Achievements,
                    },
                    Typing::RommServer => Phase::Romm {
                        page: RommPage::Main { cursor: 0 },
                        note: None,
                    },
                    Typing::KioskUnlock => Phase::Shelf,
                    Typing::KioskSetSecret { .. } => Phase::Kiosk {
                        page: KioskPage::Main { cursor },
                    },
                    Typing::AppName => {
                        if let Some(apps) = &mut self.apps {
                            apps.cancel_typing();
                        }
                        Phase::Apps
                    }
                    Typing::CustomCoreRepo => Phase::CoreDownloads { cursor },
                    Typing::UpdateServer => Phase::Updates { cursor },
                    _ => Phase::Networks { cursor, note: None },
                };
            }
            Typed::Done(text) => match typing {
                Typing::AppName => {
                    self.held_dir = None;
                    if let Some(apps) = &mut self.apps {
                        apps.typed(text);
                    }
                    self.phase = Phase::Apps;
                }
                Typing::CustomCoreRepo => {
                    if let Err(e) = crate::custom_cores::parse_github_spec(&text) {
                        self.refuse_keyboard(&e);
                        return;
                    }
                    self.held_dir = None;
                    self.start_github_core_install(text);
                    self.phase = Phase::CoreDownloads { cursor };
                }
                Typing::UpdateServer => match Server::parse(&text) {
                    Ok(server) => {
                        self.held_dir = None;
                        self.with_updates(|u| u.try_server(server));
                        self.phase = Phase::Updates { cursor };
                    }
                    Err(e) => self.refuse_keyboard(&e),
                },
                Typing::Hostname => {
                    if !crate::baseos::valid_hostname(&text) {
                        self.refuse_keyboard(crate::baseos::HOSTNAME_HINT);
                        return;
                    }
                    let result = self
                        .root
                        .as_deref()
                        .ok_or_else(|| std::io::Error::other("No card"))
                        .and_then(|root| crate::baseos::set_hostname(root, &text));
                    match result {
                        Ok(()) => {
                            self.held_dir = None;
                            self.cheevo_line("Restart to use the new name".into());
                            self.hostname = text;
                            self.phase = Phase::QuickMenu {
                                row: QuickRow::Hostname,
                            };
                        }
                        Err(e) => self.refuse_keyboard(&format!("Could not save the name: {e}")),
                    }
                }
                Typing::Search { .. } => {
                    if text.trim().is_empty() {
                        self.held_dir = None;
                        self.phase = Phase::Shelf;
                        return self.random_game();
                    }
                    self.held_dir = None;
                    self.search_for(&text);
                }
                Typing::RommServer => {
                    let Some(server) = crate::romm::normalise(&text) else {
                        self.refuse_keyboard("Type the server's address, as host:port");
                        return;
                    };
                    self.held_dir = None;
                    let note = self.set_romm_server(server);
                    self.phase = Phase::Romm {
                        page: RommPage::Main { cursor: 0 },
                        note,
                    };
                }
                Typing::KioskUnlock => {
                    if text != self.kiosk.secret {
                        let msg = match self.kiosk.auth {
                            KioskAuth::Pin => "Incorrect PIN",
                            KioskAuth::Password => "Incorrect password",
                        };
                        self.refuse_keyboard(msg);
                        return;
                    }
                    self.held_dir = None;
                    self.kiosk.active = false;
                    self.save_kiosk();
                    self.apply_kiosk_filter();
                    self.phase = Phase::QuickMenu {
                        row: QuickRow::Kiosk,
                    };
                }
                Typing::KioskSetSecret { activate } => {
                    if let Err(msg) = kiosk::valid_secret(self.kiosk.auth, &text) {
                        self.refuse_keyboard(msg);
                        return;
                    }
                    self.held_dir = None;
                    self.kiosk.secret = text;
                    if activate {
                        self.kiosk.active = true;
                        self.save_kiosk();
                        self.apply_kiosk_filter();
                        self.phase = Phase::Shelf;
                    } else {
                        self.save_kiosk();
                        self.phase = Phase::Kiosk {
                            page: KioskPage::Main { cursor },
                        };
                    }
                }
                Typing::SsUser if text.is_empty() => {
                    self.held_dir = None;
                    let note = self.save_ss_login("", "");
                    self.phase = Phase::GameArt { cursor, note };
                }
                Typing::SsUser => {
                    if text.chars().count() > 64 {
                        self.refuse_keyboard("Use up to 64 characters");
                        return;
                    }
                    self.held_dir = None;
                    self.phase = Phase::Keyboard {
                        keys: Keyboard::new(KeyLayout::General, "Password", Some(&text), ""),
                        typing: Typing::SsPassword(text),
                        cursor,
                    };
                }
                Typing::SsPassword(user) => {
                    if !(1..=64).contains(&text.chars().count()) {
                        self.refuse_keyboard("Use 1–64 characters");
                        return;
                    }
                    self.held_dir = None;
                    let note = self.save_ss_login(&user, &text);
                    self.phase = Phase::GameArt { cursor, note };
                }
                Typing::RaUser if text.is_empty() => {
                    self.held_dir = None;
                    let line = match self.root.as_deref().map(crate::cheevos::sign_out) {
                        Some(Ok(())) => "Signed out of RetroAchievements".to_string(),
                        Some(Err(e)) => format!("Could not sign out: {e}"),
                        None => "No card to sign out on".to_string(),
                    };
                    self.cheevo_line(line);
                    self.phase = Phase::QuickMenu {
                        row: QuickRow::Achievements,
                    };
                }
                Typing::RaUser => {
                    if text.chars().count() > 64 {
                        self.refuse_keyboard("Use up to 64 characters");
                        return;
                    }
                    self.held_dir = None;
                    self.phase = Phase::Keyboard {
                        keys: Keyboard::new(KeyLayout::General, "Password", Some(&text), ""),
                        typing: Typing::RaPassword(text),
                        cursor,
                    };
                }
                Typing::RaPassword(user) => {
                    if !(1..=64).contains(&text.chars().count()) {
                        self.refuse_keyboard("Use 1–64 characters");
                        return;
                    }
                    self.held_dir = None;
                    let (tx, rx) = std::sync::mpsc::channel();
                    let spawned = std::thread::Builder::new()
                        .name("slot-ra-sign-in".into())
                        .spawn(move || {
                            let _ = tx.send(crate::cheevos::sign_in(&user, &text));
                        });
                    if spawned.is_ok() {
                        self.ra_sign_in = Some(rx);
                        self.cheevo_line("Signing in to RetroAchievements...".into());
                    }
                    self.phase = Phase::QuickMenu {
                        row: QuickRow::Achievements,
                    };
                }
                Typing::RootPassword { then } => {
                    if !(4..=63).contains(&text.chars().count()) {
                        self.refuse_keyboard("Use 4–63 characters");
                        return;
                    }
                    self.held_dir = None;
                    self.state.password = Some(text);
                    let mut note = None;
                    match then {
                        Some(ServiceRow::Sharing) => self.state.samba = true,
                        Some(ServiceRow::Syncthing) => {
                            self.state.syncthing = true;
                            note = self.stop_romm_saves();
                        }
                        _ => {}
                    }
                    self.services_changed();
                    self.phase = Phase::Services { cursor, note };
                }
                Typing::Password(ssid) => {
                    if !(8..=63).contains(&text.chars().count()) {
                        self.refuse_keyboard("Use 8–63 characters");
                        return;
                    }
                    self.held_dir = None;
                    self.with_wifi(|w| w.join(&ssid, Some(&text)));
                    self.phase = Phase::Networks { cursor, note: None };
                }
                Typing::HiddenName => {
                    if text.is_empty() {
                        return;
                    }
                    if text.chars().count() > 32 {
                        self.refuse_keyboard("Use 1–32 characters");
                        return;
                    }
                    self.held_dir = None;
                    self.phase = Phase::Keyboard {
                        keys: Keyboard::new(
                            KeyLayout::General,
                            "Password",
                            Some("Leave it empty for an open network"),
                            "",
                        ),
                        typing: Typing::HiddenPassword(text),
                        cursor,
                    };
                }
                Typing::HiddenPassword(ssid) => {
                    if !text.is_empty() && !(8..=63).contains(&text.chars().count()) {
                        self.refuse_keyboard("Use 8–63 characters, or leave it empty");
                        return;
                    }
                    self.held_dir = None;
                    let psk = Some(text.as_str()).filter(|p| !p.is_empty());
                    self.with_wifi(|w| w.join(&ssid, psk));
                    self.phase = Phase::Networks { cursor, note: None };
                }
            },
        }
    }

    /// The page the frontend should draw for the phase, if it is one slot lays out whole.
    pub fn page_model(&self) -> Option<PageModel> {
        if let Some(side) = &self.side {
            return Some(side.model());
        }
        if let Some(c) = &self.controls {
            return Some(PageModel::List(self.controls_page(c)));
        }
        if let Some(m) = &self.shader_params {
            return Some(PageModel::List(self.shader_params_page(m)));
        }
        if let (Some((options, cursor)), Phase::Playing { .. }) = (&self.core_options, &self.phase)
        {
            return Some(PageModel::List(self.core_options_page(options, *cursor)));
        }
        if let (Some(cursor), Phase::Playing { .. }) = (self.cheats_page, &self.phase) {
            return Some(if self.cheats.is_empty() {
                PageModel::Text(self.cheats_empty_page())
            } else {
                PageModel::List(self.cheats_list(cursor))
            });
        }
        if let (Some(picker), Phase::Playing { .. }) = (&self.save_backups, &self.phase) {
            return Some(PageModel::List(
                picker.page(self.wall_secs() - self.utc_secs()),
            ));
        }
        if let (Some(cursor), Phase::Playing { .. }) = (self.game_cast, &self.phase) {
            return Some(PageModel::List(self.cast_page(cursor)));
        }
        match &self.phase {
            Phase::Networks { cursor, note } => Some(PageModel::List(
                self.networks_page(*cursor, note.as_deref()),
            )),
            Phase::Devices { cursor } => Some(PageModel::List(self.devices_page(*cursor))),
            Phase::Casting { cursor } => Some(PageModel::List(self.cast_page(*cursor))),
            Phase::Services { cursor, note } => Some(PageModel::List(
                self.services_page(*cursor, note.as_deref()),
            )),
            Phase::Updates { cursor } => Some(match self.server_warning() {
                Some(warning) => PageModel::Text(warning),
                None => PageModel::List(self.updates_page(*cursor)),
            }),
            Phase::CoreDownloads { cursor } => {
                Some(PageModel::List(self.core_downloads_page(*cursor)))
            }
            Phase::Cores { cursor } => self.cores_page(*cursor).map(PageModel::List),
            Phase::Bios { cursor } => Some(PageModel::List(self.bios_page(*cursor))),
            Phase::Search { cursor } => Some(PageModel::List(self.search_page(*cursor))),
            Phase::Info { page } => self.info_page(*page).map(|(p, _)| PageModel::Text(p)),
            Phase::Kiosk { page } => Some(PageModel::List(self.kiosk_list_page(*page))),
            Phase::Trophies(t) if t.picker.is_some() => Some(PageModel::List(t.picker_page())),
            Phase::GameArt { cursor, note } => Some(PageModel::List(
                self.game_art_page(*cursor, note.as_deref()),
            )),
            Phase::Romm {
                page: RommPage::SignIn,
                ..
            } => Some(PageModel::Qr(self.romm_sign_in_page())),
            Phase::Romm { page, note } => {
                Some(PageModel::List(self.romm_page(*page, note.as_deref())))
            }
            Phase::Playtime { cursor, sort } => Some(PageModel::App(slot_ui::AppPage::Playtime(
                self.playtime_page(*cursor, *sort),
            ))),
            Phase::Retroshelf {
                page: RetroshelfPage::SignIn,
                ..
            } => Some(PageModel::Qr(self.retroshelf_sign_in_page())),
            Phase::Retroshelf { page, note } => Some(PageModel::List(
                self.retroshelf_page(*page, note.as_deref()),
            )),
            Phase::TailscaleLogin => match &self.services_view.tailnet {
                Tailnet::SignIn(url) => Some(PageModel::Qr(QrPage {
                    title: "Tailscale".into(),
                    status: "Scan to sign in, or open the link on another device".into(),
                    url: url.clone(),
                    legends: vec![back_legend(), Legend::new(ButtonLegend::X, "Turn Off")],
                })),
                _ => None,
            },
            Phase::Apps | Phase::AppEjecting { .. } => {
                let music = self.music.as_ref().map(Music::view);
                self.apps.as_ref()?.page(music.as_ref())
            }
            Phase::StickLed(edit) => Some(PageModel::Screen(slot_ui::AppPage::StickLed(
                self.stick_led_page(edit),
            ))),
            Phase::Upload { note } => Some(PageModel::Qr(QrPage {
                title: "Upload from Phone".into(),
                status: match (note, self.upload_url()) {
                    (Some(note), _) => note.clone(),
                    (None, Some(_)) => "Scan to send files, bezels or wallpapers".into(),
                    (None, None) => "Waiting for an address on the Wi-Fi".into(),
                },
                url: self.upload_url().unwrap_or_default(),
                legends: vec![back_legend()],
            })),
            Phase::SyncthingId => self.services_view.syncthing_id.as_ref().map(|id| {
                PageModel::Qr(QrPage {
                    title: "Syncthing".into(),
                    status: "Scan in the Syncthing app to add this device".into(),
                    url: id.clone(),
                    legends: vec![back_legend()],
                })
            }),
            _ => None,
        }
    }

    pub fn set_page_face(&mut self, tex: TexId, w: u32, h: u32) {
        self.page_face = Some((tex, w, h));
    }

    pub fn keyboard(&self) -> Option<&Keyboard> {
        match &self.phase {
            Phase::Keyboard { keys, .. } => Some(keys),
            _ => None,
        }
    }

    pub fn take_keyboard_tex(&mut self) -> Option<KeyboardTex> {
        self.keyboard_tex.take()
    }

    pub fn set_keyboard_tex(&mut self, tex: Option<KeyboardTex>) {
        self.keyboard_tex = tex;
    }

    fn networks_page(&self, cursor: usize, note: Option<&str>) -> ListPage {
        let v = &self.wifi_view;
        let nets = self.network_rows();
        let mut legends = vec![back_legend(), Legend::new(ButtonLegend::Y, "Search")];
        match nets.get(cursor.min(nets.len().saturating_sub(1))) {
            Some(NetRow::Other) => legends.push(Legend::new(ButtonLegend::A, "Join Other")),
            Some(NetRow::Network(net)) => {
                if net.saved {
                    legends.push(Legend::new(ButtonLegend::X, "Forget"));
                }
                let here = v.connected.as_deref() == Some(net.ssid.as_str());
                if !here && net.security != Security::Unsupported {
                    legends.push(Legend::new(ButtonLegend::A, "Join"));
                }
            }
            None => {}
        }
        let rows: Vec<ListRow> = nets
            .into_iter()
            .map(|row| match row {
                NetRow::Other => ListRow {
                    label: "Other network...".into(),
                    ..ListRow::default()
                },
                NetRow::Network(net) => ListRow {
                    detail: match () {
                        _ if v.connected.as_deref() == Some(net.ssid.as_str()) => {
                            "Connected".into()
                        }
                        _ if net.saved => "Saved".into(),
                        _ if net.security == Security::Unsupported => "Not supported".into(),
                        _ if net.security == Security::Open => "Open".into(),
                        _ => String::new(),
                    },
                    bars: Some(net.bars()),
                    label: net.ssid,
                    icon: None,
                },
            })
            .collect();
        let status = match (&v.busy, note.filter(|n| !n.is_empty()), &v.error) {
            (Busy::Starting, ..) => "Turning on Wi-Fi...".to_string(),
            (Busy::Joining(ssid), ..) => format!("Joining {ssid}..."),
            (_, Some(note), _) => note.to_string(),
            (_, None, Some(error)) => error.clone(),
            (Busy::Scanning, ..) => "Searching for networks...".to_string(),
            (Busy::Idle, None, None) => match (&v.connected, &v.ip) {
                (Some(ssid), Some(ip)) => format!("Connected to {ssid}, {ip}"),
                (Some(ssid), None) => format!("Connected to {ssid}"),
                (None, _) => "Not connected".to_string(),
            },
        };
        ListPage {
            title: "Wi-Fi".into(),
            status,
            cursor: cursor.min(rows.len().saturating_sub(1)),
            rows,
            legends,
        }
    }

    fn open_quick_menu(&mut self) {
        self.phase = Phase::QuickMenu {
            row: QuickRow::MAIN[0],
        };
    }

    fn quick_menu_input(&mut self, row: QuickRow, action: Action) {
        let row = match action {
            Action::GbaDown(Btn::Up) => row.up(&self.hidden_rows()),
            Action::GbaDown(Btn::Down) => row.down(&self.hidden_rows()),
            Action::GbaDown(Btn::Left) => return self.change_setting(row, false),
            Action::GbaDown(Btn::Right) => return self.change_setting(row, true),
            Action::GbaDown(Btn::A) => return self.open_quick_row(row),
            Action::GbaDown(Btn::X) => {
                if let QuickRow::ScreenOf(platform) = row {
                    self.toggle_shelf_hidden(platform);
                }
                return;
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.phase = match row.parent() {
                    Some(row) => Phase::QuickMenu { row },
                    None => Phase::Shelf,
                };
                return;
            }
            _ => return,
        };
        self.phase = Phase::QuickMenu { row };
    }

    fn toggle_shelf_hidden(&mut self, platform: Platform) {
        let hidden = !self.state.is_shelf_hidden(platform);
        self.state.set_shelf_hidden(platform, hidden);
        if hidden && !self.shelf_visible(self.shelf_at) {
            if let Some(at) = self.next_shelf(1) {
                self.shelf_at = at;
                self.shelf_platform = slot_ui::Printed::default();
                self.slot_letter = None;
                self.slot_name = SlotName::Waiting;
            }
        } else if !hidden && !self.shelf_visible(self.shelf_at) {
            if let Some(at) = self
                .shelves
                .iter()
                .position(|(r, _)| *r == Rack::Of(platform))
                .filter(|&at| self.shelf_visible(at))
            {
                self.shelf_at = at;
                self.shelf_platform = slot_ui::Printed::default();
                self.slot_letter = None;
                self.slot_name = SlotName::Waiting;
            }
        }
        self.persist();
    }

    fn in_game_menu_input(&mut self, row: QuickRow, action: Action) {
        let hidden = self.in_game_hidden();
        self.in_game_menu = match action {
            Action::GbaDown(Btn::Up) => Some(row.up(&hidden)),
            Action::GbaDown(Btn::Down) => Some(row.down(&hidden)),
            Action::GbaDown(Btn::Left) => return self.change_setting(row, false),
            Action::GbaDown(Btn::Right) => return self.change_setting(row, true),
            Action::GbaDown(Btn::A) => return self.open_in_game_row(row),
            Action::GbaDown(Btn::B) => row.parent_in_game(),
            Action::QuickMenu => return self.tap_in_game_menu(None),
            Action::Polaroids => return self.double_tap_states(),
            _ => return,
        };
    }

    fn open_in_game_row(&mut self, row: QuickRow) {
        match row {
            QuickRow::Resume => self.in_game_menu = None,
            QuickRow::States => self.open_states(),
            QuickRow::SaveBackups => self.open_save_backups(),
            QuickRow::PlayCast => {
                self.in_game_menu = None;
                self.game_cast = Some(0);
                self.with_cast(Cast::search);
            }
            QuickRow::ExitGame => self.eject(),
            QuickRow::Cheats => {
                self.in_game_menu = None;
                self.cheats_page = Some(0);
            }
            QuickRow::Controls => self.open_controls(),
            QuickRow::ShaderParams => self.open_shader_params(self.playing_platform(), true),
            _ => {
                if let Some(child) = row.child() {
                    // The page's first row may be hidden, as the disc is for a one-disc game.
                    let shown = child.shown(&self.in_game_hidden());
                    self.in_game_menu = Some(shown.first().copied().unwrap_or(child));
                }
            }
        }
    }

    fn tap_in_game_menu(&mut self, to: Option<QuickRow>) {
        self.menu_tap = Some((self.now(), self.in_game_menu));
        self.in_game_menu = to;
    }

    /// The panel the game's screen shows: the menu in hand, or the one on its way out while its
    /// strip slides away. Keeping it up until the strip is gone makes the close one motion rather
    /// than the panel vanishing and the strip jumping after it.
    /// How far the game's strip has slid up over the picture, 0 to 1.
    pub fn menu_strip(&self) -> f32 {
        self.footer
    }

    pub fn in_game_menu_panel(&self) -> Option<QuickRow> {
        self.in_game_menu_shown()
            .or_else(|| self.footer_row.filter(|_| self.footer > 0.0))
    }

    fn in_game_menu_shown(&self) -> Option<QuickRow> {
        match self.menu_tap {
            Some((at, None)) if self.now().saturating_sub(at) < MENU_REVEAL_MS => None,
            _ => self.in_game_menu,
        }
    }

    fn double_tap_states(&mut self) {
        if let Some((at, before)) = self.menu_tap.take() {
            if self.now().saturating_sub(at) <= MENU_DOUBLE_TAP_MS {
                self.in_game_menu = before;
            }
        }
        match self.in_game_menu {
            Some(_) => self.open_states(),
            None => self.open_polaroids(),
        }
    }

    fn open_states(&mut self) {
        self.in_game_menu = None;
        self.open_polaroids();
        match self.phase {
            Phase::Polaroids { .. } => self.states_from_menu = true,
            _ => self.in_game_menu = Some(QuickRow::States),
        }
    }

    fn open_quick_row(&mut self, row: QuickRow) {
        match row {
            QuickRow::Hostname => {
                let name = self.hostname.clone();
                self.phase = Phase::Keyboard {
                    keys: Keyboard::new(KeyLayout::Host, "Hostname", None, &name),
                    typing: Typing::Hostname,
                    cursor: 0,
                };
            }
            QuickRow::StickLedColor => {
                let rgb = self.state.stick_led_color.rgb();
                let (hue, sat, val) = slot_ui::stick_led::rgb_to_hsv(rgb);
                self.phase = Phase::StickLed(StickLedEdit::ColorPicker {
                    hue,
                    sat,
                    val: val.max(10),
                    cursor: 0,
                    stop: None,
                    original: rgb,
                });
                self.preview_stick_led_rgb(rgb);
            }
            QuickRow::StickLedSequence => {
                self.phase = Phase::StickLed(StickLedEdit::Sequence { cursor: 0 });
                if let Some(&rgb) = self.state.stick_led_sequence.first() {
                    self.preview_stick_led_rgb(rgb);
                }
            }
            QuickRow::SleepAfter | QuickRow::PowerOffAfter | QuickRow::BootLogo => {
                self.change_setting(row, true)
            }
            QuickRow::TimeZone => self.open_time_zone(),
            QuickRow::DateTime => {
                let offset = (self.wall_offset_secs() / 60) as i16;
                self.phase = clock_screen(self.utc_secs(), offset, true);
            }
            QuickRow::About => {
                self.about_back = false;
                self.about_flip = 0.0;
                self.phase = Phase::About;
            }
            QuickRow::Controls => self.open_controls(),
            // Only in a game, where its page opens from the game's menu.
            QuickRow::Cheats => {}
            QuickRow::Services => {
                self.phase = Phase::Services {
                    cursor: 0,
                    note: None,
                }
            }
            QuickRow::GameArt => {
                self.phase = Phase::GameArt {
                    cursor: 0,
                    note: None,
                }
            }
            QuickRow::Romm => {
                self.phase = Phase::Romm {
                    page: RommPage::Main { cursor: 0 },
                    note: None,
                }
            }
            QuickRow::Playtime => {
                self.open_playtime(0, PlaytimeSort::MostPlayed);
            }
            QuickRow::CartStudio => {
                self.open_studio_browser();
            }
            QuickRow::Retroshelf => {
                self.phase = Phase::Retroshelf {
                    page: RetroshelfPage::Main { cursor: 0 },
                    note: None,
                }
            }
            QuickRow::Achievements => {
                let user = self.cheevos_account().map(|a| a.user).unwrap_or_default();
                let waiting = self.root.as_deref().map_or(0, crate::cheevos::pending);
                if waiting > 0 {
                    self.cheevo_line(match waiting {
                        1 => "1 achievement earned offline waits for the Wi-Fi".into(),
                        n => format!("{n} achievements earned offline wait for the Wi-Fi"),
                    });
                }
                self.phase = Phase::Keyboard {
                    keys: Keyboard::new(
                        KeyLayout::General,
                        "RetroAchievements",
                        Some("Username, or leave empty to sign out"),
                        &user,
                    ),
                    typing: Typing::RaUser,
                    cursor: 0,
                };
            }
            QuickRow::Updates => {
                self.update_seen = true;
                self.phase = Phase::Updates { cursor: 0 };
                if self.updates_view.unslot.stage == Stage::Unchecked {
                    self.with_updates(Updates::check);
                }
            }
            QuickRow::Cores => {
                self.phase = Phase::CoreDownloads { cursor: 0 };
                if self.cores_view.listed.is_none() {
                    self.with_cores(CoreDownloads::check);
                }
            }
            QuickRow::Bios => {
                self.open_bios(0);
            }
            QuickRow::Upload => self.open_upload(),
            QuickRow::Cast => {
                self.phase = Phase::Casting { cursor: 0 };
                // TVs come and go, so each visit looks again.
                self.with_cast(Cast::search);
            }
            QuickRow::BtDevices => {
                self.phase = Phase::Devices { cursor: 0 };
                // Open on what is paired; a search only when there is nothing yet.
                if !self.bt_view.devices.iter().any(|d| d.paired) {
                    self.with_bluetooth(Bluetooth::search);
                }
            }
            QuickRow::WifiNetworks => {
                self.phase = Phase::Networks {
                    cursor: 0,
                    note: None,
                };
                self.with_wifi(Wifi::scan);
            }
            QuickRow::Restart => {
                self.flush_resume();
                self.begin_restart();
            }
            QuickRow::ShutDown => self.hold_power(),
            QuickRow::Reload => {
                self.flush_resume();
                self.begin_reload();
            }
            QuickRow::Screen
            | QuickRow::Game
            | QuickRow::General
            | QuickRow::Network
            | QuickRow::Online
            | QuickRow::Power
            | QuickRow::ScreenOf(_) => {
                if let Some(row) = row.child() {
                    let row = row.shown(&self.hidden_rows())[0];
                    self.phase = Phase::QuickMenu { row };
                }
            }
            QuickRow::ShaderParamsOf(platform) => self.open_shader_params(platform, false),
            QuickRow::Kiosk => {
                self.phase = Phase::Kiosk {
                    page: KioskPage::Main { cursor: 0 },
                };
            }
            QuickRow::TrophyRoom => self.open_trophy_room(),
            QuickRow::ShaderParams
            | QuickRow::Scale
            | QuickRow::ScaleOf(_)
            | QuickRow::Stretch
            | QuickRow::StretchOf(_)
            | QuickRow::EjectSave
            | QuickRow::Turbo
            | QuickRow::Rewind
            | QuickRow::FastForward
            | QuickRow::FastForwardSound
            | QuickRow::Disc
            | QuickRow::ColourCorrectionOf(_)
            | QuickRow::ShaderOf(_)
            | QuickRow::GbPalettes
            | QuickRow::RunAhead
            | QuickRow::Rumble
            | QuickRow::DpadStick
            | QuickRow::ShowFps
            | QuickRow::LeftStick
            | QuickRow::AutoCores
            | QuickRow::ArtAsleep
            | QuickRow::Hardcore
            | QuickRow::Theme
            | QuickRow::Clock
            | QuickRow::MenuSounds
            | QuickRow::Haptics
            | QuickRow::StickLed
            | QuickRow::TvSound
            | QuickRow::Recents
            | QuickRow::ShowHidden
            | QuickRow::ShowTitles
            | QuickRow::Wallpaper
            | QuickRow::WallpaperTint
            | QuickRow::BatteryDisplay
            | QuickRow::Resume
            | QuickRow::States
            | QuickRow::SaveBackups
            | QuickRow::PlayCast
            | QuickRow::Settings
            | QuickRow::ExitGame
            | QuickRow::PlayScreen
            | QuickRow::PlayGameplay
            | QuickRow::Saturation
            | QuickRow::Contrast
            | QuickRow::PlaySaturation
            | QuickRow::PlayContrast
            | QuickRow::Blending
            | QuickRow::BlendingOf(_)
            | QuickRow::Shader
            | QuickRow::ColourCorrection
            | QuickRow::Palette
            | QuickRow::BezelOf(_)
            | QuickRow::Wifi
            | QuickRow::Bluetooth
            | QuickRow::Bezel => {}
        }
    }

    fn change_setting(&mut self, row: QuickRow, right: bool) {
        if row == QuickRow::BootLogo {
            let Some(root) = &self.root else {
                return;
            };
            let choices = crate::bootlogo::choices(root);
            let at = choices
                .iter()
                .position(|c| {
                    c == self
                        .logo_queue
                        .back()
                        .or(self.logo_cursor.as_ref())
                        .unwrap_or(&self.state.boot_logo)
                })
                .unwrap_or(0);
            let at = (at + if right { 1 } else { choices.len() - 1 }) % choices.len();
            self.select_boot_logo(choices[at].clone());
            return;
        }
        let row = self.playing_row(row);
        if row == QuickRow::Bluetooth {
            self.state.bluetooth = !self.state.bluetooth;
            match self.state.bluetooth {
                true => self.with_bluetooth(Bluetooth::turn_on),
                false => self.with_bluetooth(Bluetooth::turn_off),
            }
            self.persist();
            return;
        }
        if row == QuickRow::Wifi {
            self.state.wifi = !self.state.wifi;
            match self.state.wifi {
                true => self.with_wifi(Wifi::turn_on),
                false => self.with_wifi(Wifi::turn_off),
            }
            self.persist();
            return;
        }
        if row == QuickRow::Palette {
            let to = match right {
                true => self.state.gb_palette.next(),
                false => self.state.gb_palette.prev(),
            };
            self.state.gb_palette = to;
            self.palette_pending = Some(to);
            self.persist();
            return;
        }
        if row == QuickRow::Disc {
            let (count, at) = self.disks;
            if count > 1 {
                let to = (at + if right { 1 } else { count - 1 }) % count;
                self.disks.1 = to;
                self.disc_pending = Some(to);
            }
            return;
        }
        if let QuickRow::BezelOf(platform) = row {
            self.cycle_bezel(platform, right);
            self.persist();
            return;
        }
        if let QuickRow::ScaleOf(platform) = row {
            self.cycle_scale(platform, right);
            self.persist();
            return;
        }
        if let QuickRow::StretchOf(platform) = row {
            self.cycle_stretch(platform, right);
            self.persist();
            return;
        }
        if let QuickRow::BlendingOf(platform) = row {
            let screen = self.state.screen_mut(platform);
            screen.blending = screen.blending.step(right);
            self.persist();
            return;
        }
        if let QuickRow::ShaderOf(platform) = row {
            self.cycle_shader(platform, right);
            self.persist();
            return;
        }
        if row == QuickRow::Wallpaper {
            self.cycle_wallpaper(right);
            self.persist();
            return;
        }
        if row == QuickRow::Theme {
            let choices = Appearance::choices(&self.own_slots());
            self.state.appearance = self.resolved_appearance().step(&choices, right);
            self.own_slot_light = None;
            self.persist();
            return;
        }
        if row == QuickRow::Recents {
            self.state.show_recents = !self.state.show_recents;
            self.restock_recents();
            self.persist();
            return;
        }
        if let QuickRow::Saturation | QuickRow::Contrast = row {
            let (level, max) = match row {
                QuickRow::Saturation => (&mut self.state.saturation, SATURATION_MAX),
                _ => (&mut self.state.contrast, CONTRAST_MAX),
            };
            *level = match right {
                true => up(*level, 1, max),
                false => level.saturating_sub(1),
            };
            self.persist_soon();
            return;
        }
        if row == QuickRow::ShowTitles {
            self.state.show_titles = !self.state.show_titles;
            self.persist();
            return;
        }
        if row == QuickRow::ShowHidden {
            self.state.show_hidden = !self.state.show_hidden;
            self.apply_kiosk_filter();
            self.persist();
            return;
        }
        let s = &mut self.state;
        match row {
            QuickRow::SleepAfter => {
                s.sleep_after = next_minutes(s.sleep_after, &[0, 1, 3, 5, 10], right)
            }
            QuickRow::PowerOffAfter => {
                s.power_off_after = next_minutes(s.power_off_after, &[1, 3, 5, 10, 30, 0], right)
            }
            QuickRow::Hostname | QuickRow::BootLogo => return,
            QuickRow::FastForward => {
                let to = ff_next(s.ff_speed, right);
                if to == s.ff_speed {
                    return;
                }
                s.ff_speed = to;
            }
            QuickRow::FastForwardSound => s.ff_sound = !s.ff_sound,
            QuickRow::ColourCorrectionOf(p) => {
                let screen = s.screen_mut(p);
                screen.colour_correction = !screen.colour_correction;
                self.colour_pending = Some(self.colour_correction());
            }
            QuickRow::Rumble => s.rumble = !s.rumble,
            QuickRow::DpadStick => s.dpad_stick = !s.dpad_stick,
            QuickRow::ShowFps => s.show_fps = !s.show_fps,
            QuickRow::LeftStick => s.left_stick_dpad = !s.left_stick_dpad,
            QuickRow::AutoCores => s.auto_cores = !s.auto_cores,
            QuickRow::ArtAsleep => s.art_asleep = !s.art_asleep,
            QuickRow::Hardcore => {
                s.hardcore = !s.hardcore;
                if !s.hardcore && self.hardcore_game == HardcoreGame::On {
                    self.hardcore_game = HardcoreGame::Dropped;
                }
            }
            QuickRow::EjectSave => s.eject_save = !s.eject_save,
            QuickRow::Turbo => s.turbo = !s.turbo,
            QuickRow::Rewind => s.rewind = !s.rewind,
            QuickRow::GbPalettes => s.gb_palettes = !s.gb_palettes,
            QuickRow::RunAhead => {
                let n = RUN_AHEAD_MAX + 1;
                s.runahead = (s.runahead + if right { 1 } else { n - 1 }) % n;
            }
            QuickRow::Theme => {}
            QuickRow::Clock => s.clock_12h = !s.clock_12h,
            QuickRow::MenuSounds => s.menu_sounds = !s.menu_sounds,
            QuickRow::Haptics => s.haptics = !s.haptics,
            QuickRow::StickLed => {
                s.stick_led = s.stick_led.step(right);
                let rest = dim_rgb(self.state.stick_led_color.rgb(), 0.6);
                self.reactive_led.reset(rest);
                let cfg = self.stick_led_config();
                if let Some(power) = &mut self.power {
                    power.set_stick_led(cfg);
                }
            }
            QuickRow::StickLedColor => {
                s.stick_led_color = s.stick_led_color.step(right);
                let rest = dim_rgb(self.state.stick_led_color.rgb(), 0.6);
                self.reactive_led.reset(rest);
                let cfg = self.stick_led_config();
                if let Some(power) = &mut self.power {
                    power.set_stick_led(cfg);
                }
            }
            QuickRow::TvSound => s.tv_sound = !s.tv_sound,
            QuickRow::WallpaperTint => s.wallpaper_tint = s.wallpaper_tint.step(right),
            QuickRow::BatteryDisplay => s.battery_display = s.battery_display.step(right),
            QuickRow::Wallpaper
            | QuickRow::Recents
            | QuickRow::ShowHidden
            | QuickRow::ShowTitles
            | QuickRow::DateTime
            | QuickRow::TimeZone
            | QuickRow::About
            | QuickRow::Screen
            | QuickRow::Game
            | QuickRow::General
            | QuickRow::Resume
            | QuickRow::States
            | QuickRow::SaveBackups
            | QuickRow::Settings
            | QuickRow::ExitGame
            | QuickRow::PlayScreen
            | QuickRow::PlayGameplay
            | QuickRow::Saturation
            | QuickRow::Contrast
            | QuickRow::PlaySaturation
            | QuickRow::PlayContrast
            | QuickRow::Blending
            | QuickRow::BlendingOf(_)
            | QuickRow::Shader
            | QuickRow::ColourCorrection
            | QuickRow::Palette
            | QuickRow::Disc
            | QuickRow::ScreenOf(_)
            | QuickRow::ShaderOf(_)
            | QuickRow::ShaderParams
            | QuickRow::ShaderParamsOf(_)
            | QuickRow::Scale
            | QuickRow::ScaleOf(_)
            | QuickRow::Stretch
            | QuickRow::StretchOf(_)
            | QuickRow::BezelOf(_)
            | QuickRow::Network
            | QuickRow::Online
            | QuickRow::Wifi
            | QuickRow::WifiNetworks
            | QuickRow::Bluetooth
            | QuickRow::BtDevices
            | QuickRow::Cast
            | QuickRow::Upload
            | QuickRow::PlayCast
            | QuickRow::Services
            | QuickRow::Updates
            | QuickRow::Cores
            | QuickRow::Bios
            | QuickRow::GameArt
            | QuickRow::Romm
            | QuickRow::Achievements
            | QuickRow::TrophyRoom
            | QuickRow::Retroshelf
            | QuickRow::Playtime
            | QuickRow::CartStudio
            | QuickRow::Kiosk
            | QuickRow::Power
            | QuickRow::Restart
            | QuickRow::ShutDown
            | QuickRow::Reload
            | QuickRow::Controls
            | QuickRow::Cheats
            | QuickRow::StickLedSequence
            | QuickRow::Bezel => return,
        }
        self.persist();
    }

    pub fn apply_at(&mut self, action: Action, now: Millis) {
        self.clock = now as f64;
        self.apply(action);
    }

    fn step_shader(&mut self, right: bool) {
        if !matches!(self.phase, Phase::Inserting { .. } | Phase::Playing { .. }) {
            return;
        }
        let platform = self.playing_platform();
        let screen = self.state.screen_mut(platform);
        // The hotkey steps the built-in shaders, leaving any file.
        screen.custom_shader = None;
        let shader = &mut screen.shader;
        *shader = shader.step(platform.spec().shaders, right);
        let said = match *shader {
            Shader::Off => Toast::ShaderOff,
            Shader::Lcd3x => Toast::ShaderLcd3x,
            Shader::Grid => Toast::ShaderGrid,
            Shader::Dot => Toast::ShaderDot,
            Shader::Simpletex => Toast::ShaderSimpletex,
        };
        self.persist();
        self.hud.toast(said, self.now());
    }

    fn adjust(&mut self, action: Action) -> bool {
        if action == Action::MuteToggle {
            self.mute_toggle();
            return true;
        }
        if self.in_game_menu.is_some()
            && matches!(
                action,
                Action::ShaderNext
                    | Action::ShaderPrev
                    | Action::PaletteNext
                    | Action::PalettePrev
                    | Action::ColourCorrectionToggle
                    | Action::DpadStickToggle
            )
        {
            return true;
        }
        if let Action::ShaderNext | Action::ShaderPrev = action {
            self.step_shader(action == Action::ShaderNext);
            return true;
        }
        if let Action::PaletteNext | Action::PalettePrev = action {
            if self.palette_live && matches!(self.phase, Phase::Playing { .. }) {
                let to = match action {
                    Action::PalettePrev => self.state.gb_palette.prev(),
                    _ => self.state.gb_palette.next(),
                };
                self.state.gb_palette = to;
                self.palette_pending = Some(to);
                self.persist();
                self.hud.toast(Toast::Palette(to), self.now());
            }
            return true;
        }
        if action == Action::ColourCorrectionToggle {
            self.change_setting(QuickRow::ColourCorrectionOf(self.playing_platform()), true);
            let said = match self.colour_correction() {
                true => Toast::ColourOn,
                false => Toast::ColourOff,
            };
            self.hud.toast(said, self.now());
            return true;
        }
        if action == Action::DpadStickToggle {
            self.change_setting(QuickRow::DpadStick, true);
            let said = match self.state.dpad_stick {
                true => Toast::DpadStickOn,
                false => Toast::DpadStickOff,
            };
            self.hud.toast(said, self.now());
            return true;
        }
        if let Action::BrightnessUp | Action::BrightnessDown = action {
            self.step_brightness(action == Action::BrightnessUp);
            let (level, muted, now) = (self.brightness_level(), self.muted(), self.now());
            self.hud.show(HudKind::Brightness, level, muted, now);
            return true;
        }
        let s = &self.state;
        let (kind, value) = match action {
            Action::BlueLightUp => (HudKind::BlueLight, up(s.blue_light, 1, BLUE_LIGHT_MAX)),
            Action::BlueLightDown => (HudKind::BlueLight, s.blue_light.saturating_sub(1)),
            Action::VolumeUp => (HudKind::Volume, up(self.level(), VOLUME_STEP, VOLUME_MAX)),
            Action::VolumeDown => (HudKind::Volume, self.level().saturating_sub(VOLUME_STEP)),
            _ => return false,
        };
        if kind == HudKind::Volume {
            self.remember_volume();
        }
        let level = match kind {
            HudKind::BlueLight => &mut self.state.blue_light,
            HudKind::Volume if self.headphones => &mut self.state.volume_hp,
            HudKind::Volume => &mut self.state.volume,
            HudKind::Brightness | HudKind::Rewind => return false,
        };
        let moved = *level != value;
        *level = value;
        let unmuted = kind == HudKind::Volume && std::mem::take(self.muted_mut());
        let (shown, now) = (self.hud_value(kind, value), self.now());
        self.hud.show(kind, shown, self.muted(), now);
        if moved || unmuted {
            self.persist_soon();
        }
        true
    }

    fn remember_volume(&mut self) {
        if self.vol_before.len() == 2 {
            self.vol_before.remove(0);
        }
        self.vol_before
            .push((self.level(), self.muted(), self.now()));
    }

    fn mute_toggle(&mut self) {
        let now = self.now();
        if let Some((volume, muted, _)) = self
            .vol_before
            .iter()
            .find(|(_, _, at)| now.saturating_sub(*at) <= MUTE_CHORD_MS)
            .copied()
        {
            *self.level_mut() = volume;
            *self.muted_mut() = muted;
        }
        self.vol_before.clear();
        let muted = !self.muted();
        *self.muted_mut() = muted;
        self.hud
            .show(HudKind::Volume, self.output_volume(), muted, now);
        self.persist_soon();
    }

    fn hud_value(&self, kind: HudKind, value: u8) -> u8 {
        match kind {
            HudKind::Volume => self.output_volume(),
            _ => value,
        }
    }

    pub fn show_rewind(&mut self, fill: u8) {
        let now = self.now();
        self.hud.show(HudKind::Rewind, fill, false, now);
    }

    pub fn hide_rewind(&mut self) {
        self.hud.release_rewind();
    }

    pub fn set_ff(&mut self, ff: FfState) {
        self.hud.set_ff(ff);
    }

    pub fn ff_badge(&self) -> Option<Icon> {
        self.hud.badge()
    }

    /// One step brighter or darker: past the backlight's lowest it dims the picture.
    fn step_brightness(&mut self, brighter: bool) {
        let s = &self.state;
        let dim = match brighter {
            true => s.dim.saturating_sub(1),
            false if s.brightness <= BRIGHTNESS_MIN => up(s.dim, 1, DIM_MAX),
            false => s.dim,
        };
        if dim != s.dim {
            self.state.dim = dim;
            self.persist_soon();
            return;
        }
        let to = match brighter {
            true => up(s.brightness, 1, BRIGHTNESS_MAX),
            false => s.brightness.saturating_sub(1).max(BRIGHTNESS_MIN),
        };
        if to == self.state.brightness {
            return;
        }
        self.state.brightness = to;
        if let Some(power) = &mut self.power {
            power.set_backlight(to);
        }
        self.persist_soon();
    }

    /// How the playing game's frames blend, for the compositor.
    pub fn frame_blend(&self) -> slot_gfx::FrameBlend {
        match self.state.screen(self.playing_platform()).blending {
            Blending::Off => slot_gfx::FrameBlend::Off,
            Blending::Mix => slot_gfx::FrameBlend::Mix,
            Blending::Ghosting => slot_gfx::FrameBlend::Ghosting,
        }
    }

    /// Whose LCD the playing game's ghosting follows.
    pub fn lcd(&self) -> slot_gfx::Lcd {
        match self.playing_platform() {
            Platform::Gb => slot_gfx::Lcd::Dmg,
            Platform::Gbc => slot_gfx::Lcd::Gbc,
            _ => slot_gfx::Lcd::Gba,
        }
    }

    pub fn saturation(&self) -> u8 {
        self.state.saturation
    }

    pub fn contrast(&self) -> u8 {
        self.state.contrast
    }

    pub fn dim(&self) -> u8 {
        self.state.dim
    }

    /// Brightness as the HUD shows it: the dim steps under the backlight's.
    pub fn brightness_level(&self) -> u8 {
        DIM_MAX - self.state.dim.min(DIM_MAX) + self.state.brightness.saturating_sub(BRIGHTNESS_MIN)
    }

    pub fn blue_light(&self) -> u8 {
        self.state.blue_light
    }

    pub fn brightness(&self) -> u8 {
        self.state.brightness
    }

    pub fn volume(&self) -> u8 {
        self.level()
    }

    fn level(&self) -> u8 {
        if self.headphones {
            self.state.volume_hp
        } else {
            self.state.volume
        }
    }

    fn level_mut(&mut self) -> &mut u8 {
        if self.headphones {
            &mut self.state.volume_hp
        } else {
            &mut self.state.volume
        }
    }

    pub fn muted(&self) -> bool {
        if self.headphones {
            self.state.muted_hp
        } else {
            self.state.muted
        }
    }

    fn muted_mut(&mut self) -> &mut bool {
        if self.headphones {
            &mut self.state.muted_hp
        } else {
            &mut self.state.muted
        }
    }

    pub fn output_volume(&self) -> u8 {
        if self.muted() {
            0
        } else {
            self.level()
        }
    }

    pub fn hud_icon(&self) -> Icon {
        self.hud.glyph()
    }

    pub fn now(&self) -> Millis {
        self.clock as Millis
    }

    fn flick(&mut self, step: fn(&mut Polaroids)) {
        if let Some(p) = &mut self.polaroids {
            step(p);
        }
    }

    pub fn update(&mut self, dt: f32) {
        if let Phase::Trophies(t) = &mut self.phase {
            t.tick(dt);
            if matches!(t.mode, crate::trophies::TrophyViewMode::Games) && t.picker.is_none() {
                self.trophy_shelf.update(dt);
            }
        }
        self.clock += dt as f64 * 1000.0;
        if matches!(self.slot_name, SlotName::Waiting) && self.shelf_platform.face.is_some() {
            self.slot_name = SlotName::Named(self.now());
        }
        self.timers();
        self.poll_link();
        self.poll_ra_sign_in();
        self.poll_custom_core();
        self.poll_studio_fetch();
        if let Some(browser) = &mut self.studio_browser {
            browser.update(dt);
        }
        if matches!(self.phase, Phase::About) {
            let target = if self.about_back { 1.0 } else { 0.0 };
            let step = dt * 2.8;
            if (self.about_flip - target).abs() <= step {
                self.about_flip = target;
            } else if self.about_flip < target {
                self.about_flip += step;
            } else {
                self.about_flip -= step;
            }
        }
        self.expire_cheevo();
        let now = self.now();
        if !self.on_shelf() {
            self.shelf_mut().release_hold();
        }
        let mut touched = false;
        let mut stepped = false;
        let mut seated_app = false;
        let at = self.shelf_at;
        let spawn_at = self.spawn_at();
        let next = match &mut self.phase {
            Phase::Shelf => {
                let shelf = &mut self.shelves[at].1;
                let was = shelf.index;
                shelf.tick(now);
                shelf.update(dt);
                stepped = shelf.index != was;
                None
            }
            Phase::Inserting {
                cart,
                t,
                core_ready,
                resumed,
                ..
            } => {
                let was = *t;
                *t += dt;
                let at = SEATED_AT - Sfx::Insert.lead();
                touched = !*resumed && was < at && *t >= at;
                (*t >= INSERT_S.max(spawn_at) && *core_ready).then(|| Phase::Playing {
                    cart: std::mem::take(cart),
                })
            }
            Phase::Ejecting { t, .. } => {
                if self.screen <= 0.0 {
                    let was = *t;
                    *t += dt;
                    touched = was < 0.0 && *t >= 0.0;
                }
                (*t >= EJECT_S).then_some(Phase::Shelf)
            }
            Phase::AppInserting { t, .. } => {
                let was = *t;
                *t += dt;
                let at = SEATED_AT - Sfx::Insert.lead();
                touched = was < at && *t >= at;
                seated_app = *t >= INSERT_S;
                None
            }
            Phase::AppEjecting { t, .. } => {
                if self.app_power <= 0.0 {
                    let was = *t;
                    *t += dt;
                    touched = was < 0.0 && *t >= 0.0;
                }
                (*t >= EJECT_S).then_some(Phase::Shelf)
            }
            _ => None,
        };
        if stepped {
            self.cue(Sfx::Move);
        }
        if touched {
            let sfx = match self.phase {
                Phase::Ejecting { .. } | Phase::AppEjecting { .. } => Sfx::Eject,
                _ => Sfx::Insert,
            };
            self.sfx = Some(sfx);
            // The motor knocks as the cart hits home, which the insert's clip leads up to.
            match sfx {
                Sfx::Insert => self.buzz(BUZZ_SEAT_MS, (Sfx::Insert.lead() * 1000.0) as Millis),
                _ => self.buzz(BUZZ_EJECT_MS, 0),
            }
        }
        self.tick_playtime(dt);
        if seated_app {
            self.open_app(self.shelf().index);
        }
        if let Some(phase) = next {
            if matches!(self.phase, Phase::AppEjecting { .. }) {
                self.apps = None;
            }
            self.phase = phase;
            self.launched_dark = spawn_at > 0.0;
            self.refused_from = None;
            let seated = match &self.phase {
                Phase::Playing { cart } => Some(cart.clone()),
                _ => None,
            };
            if seated.is_none() {
                self.link_loaded = None;
            }
            if let Some(stem) = &seated {
                self.start_play_session(stem);
            }
            self.record_cart(seated);
        }
        self.step_screen(dt);
        self.step_footer(dt);
    }

    fn step_screen(&mut self, dt: f32) {
        let lit = matches!(self.phase, Phase::Playing { .. } | Phase::Polaroids { .. });
        let step = if lit {
            dt / POWER_ON_S
        } else {
            -dt / POWER_OFF_S
        };
        self.screen = (self.screen + step).clamp(0.0, 1.0);
        let app_lit = self.apps.is_some()
            && !matches!(
                self.phase,
                Phase::AppInserting { .. } | Phase::AppEjecting { .. }
            );
        let step = if app_lit {
            dt / POWER_ON_S
        } else {
            -dt / POWER_OFF_S
        };
        self.app_power = (self.app_power + step).clamp(0.0, 1.0);
        let docked = matches!(
            self.phase,
            Phase::Shelf | Phase::Inserting { .. } | Phase::Ejecting { .. }
        );
        let sliding = matches!(
            self.phase,
            Phase::Inserting { .. }
                | Phase::Playing { .. }
                | Phase::Polaroids { .. }
                | Phase::Ejecting { .. }
        );
        let reach = if sliding { dt / POWER_ON_S } else { 1.0 };
        self.lift = match docked {
            true => (self.lift - reach).max(0.0),
            false => (self.lift + reach).min(1.0),
        };
    }

    fn step_footer(&mut self, dt: f32) {
        let shown = match &self.phase {
            Phase::Playing { .. } => self.in_game_menu_shown(),
            // The carousel already holds this strip, so the menu does not slide it.
            Phase::QuickMenu { row } => {
                self.footer = 1.0;
                self.footer_row = Some(*row);
                return;
            }
            Phase::Ejecting { .. } => {
                self.footer = match self.screen > 0.0 {
                    true => (self.footer + dt / POWER_OFF_S).min(1.0),
                    false => 1.0,
                };
                self.footer_row = None;
                return;
            }
            _ => {
                self.footer = 0.0;
                self.footer_row = None;
                return;
            }
        };
        if let Some(row) = shown {
            self.footer_row = Some(row);
        }
        let target = if shown.is_some() { 1.0 } else { 0.0 };
        let step = dt / FOOTER_SLIDE_S;
        self.footer = if target > self.footer {
            (self.footer + step).min(target)
        } else {
            (self.footer - step).max(target)
        };
        if self.footer == 0.0 {
            self.footer_row = None;
        }
    }

    fn menu_footer_offset(&self) -> f32 {
        (1.0 - ease(self.footer)) * MOUTH_H
    }

    /// The carousel strip shares this canvas, so the picture scales in the space above it.
    /// A 4:3 game frame is a different canvas; its close keeps the full-frame scale.
    fn footer_on_carousel_canvas(&self) -> bool {
        !self.framed_panel() || self.layout() == Layout::Native
    }

    pub fn screen_footer(&self) -> f32 {
        if matches!(self.phase, Phase::Ejecting { .. })
            && self.screen > 0.0
            && self.footer_on_carousel_canvas()
        {
            MOUTH_H * ease(self.footer)
        } else {
            0.0
        }
    }

    pub fn set_panel(&mut self, panel: (u32, u32)) {
        self.panel = panel;
    }

    pub fn panel(&self) -> (u32, u32) {
        self.panel
    }

    pub fn layout(&self) -> Layout {
        // The menu's own canvas stays until its strip has slid away: the strip is placed on the
        // canvas, so on the game's it would jump up into the picture as the menu closed.
        if matches!(self.phase, Phase::Playing { .. })
            && (self.in_game_menu_panel().is_some() || self.game_page_open())
        {
            return IN_GAME_MENU;
        }
        match &self.phase {
            Phase::Playing { .. } | Phase::Polaroids { .. } => Layout::Framed,
            Phase::Ejecting { .. } if self.overlay_slide() > 0.0 => Layout::Framed,
            Phase::Doze { cart: Some(_) } => Layout::Framed,
            _ => Layout::Native,
        }
    }

    pub fn canvas(&self) -> Canvas {
        Canvas::of(self.layout(), self.panel)
    }

    pub fn overlay_slide(&self) -> f32 {
        match &self.phase {
            Phase::Ejecting { t, .. } => ((-t - (EJECT_HOLD_S - POWER_ON_S)) / POWER_ON_S)
                .clamp(0.0, 1.0)
                .min(self.eject_overlay),
            Phase::Playing { .. } | Phase::Polaroids { .. } | Phase::Doze { cart: Some(_) } => {
                self.lift
            }
            _ => 0.0,
        }
    }

    fn framed_panel(&self) -> bool {
        slot_gfx::framed(self.panel)
    }

    fn draw_powering(&self, out: &mut Vec<Draw>) {
        out.push(Draw::Rect {
            x: 0.0,
            y: 0.0,
            w: OUT_W as f32,
            h: OUT_H as f32,
            colour: [0.0, 0.0, 0.0, 1.0],
        });
        if self.game_ready && self.screen > 0.0 {
            out.push(Draw::Game);
        }
    }

    pub fn screen_power(&self) -> f32 {
        self.screen
    }

    pub fn set_game_ready(&mut self, ready: bool) {
        self.game_ready = ready;
    }

    pub fn game_ready(&self) -> bool {
        self.game_ready
    }

    pub fn game_visible(&self) -> bool {
        self.game_ready && self.screen > 0.0
    }

    pub fn tick_ms(&mut self, now: Millis) {
        self.clock = self.clock.max(now as f64);
        self.timers();
    }

    fn timers(&mut self) {
        if let Some(result) = self.logo_job.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.logo_job = None;
            let (choice, result) = result;
            let line = match result {
                Ok(()) => {
                    self.state.boot_logo = choice.clone();
                    self.persist();
                    format!("{choice} is the boot logo now")
                }
                Err(e) => e,
            };
            if let Phase::Upload { note } = &mut self.phase {
                *note = Some(line);
            } else {
                self.cheevo_line(line);
            }
            if let Some(choice) = self.logo_queue.pop_front() {
                self.select_boot_logo(choice);
            }
        }
        self.settle_loading_mark();
        crate::audio::set_tv_sound(self.state.tv_sound);
        if let Some(wifi) = &self.wifi {
            self.wifi_view = wifi.view();
        }
        if let Some(bluetooth) = &self.bluetooth {
            bluetooth.watch(matches!(self.phase, Phase::Devices { .. }));
            let view = bluetooth.view();
            // Sound goes to connected headphones, and back to the speaker when they go.
            if view.audio().map(|d| &d.mac) != self.bt_view.audio().map(|d| &d.mac) {
                crate::audio::set_route(
                    view.audio().map(|d| crate::bluetooth::alsa_device(&d.mac)),
                );
            }
            self.bt_view = view;
        }
        if let Some(cast) = &self.cast {
            self.cast_view = cast.view();
        }
        if let Some(updates) = &self.updates {
            self.updates_view = updates.view();
        }
        if let Some(cores) = &self.core_downloads {
            self.cores_view = cores.view();
        }
        self.check_online();
        self.tend_clock();
        self.take_uploads();
        self.tend_music();
        self.tend_stick_led_cycle();
        if let Some(scraper) = &self.scraper {
            self.scrape_view = scraper.view();
            self.show_scraped();
        }
        if let Some(romm) = &self.romm {
            let next = romm.view();
            let (signed, got) = (
                next.signed != self.romm_view.signed,
                next.got != self.romm_view.got,
            );
            let listed = next.games != self.romm_view.games;
            let failed = next.error.is_some() && next.error != self.romm_view.error;
            self.romm_view = next;
            if signed {
                if let Some(root) = &self.root {
                    self.romm_conf = crate::romm::read(root);
                }
            }
            // The code goes once it has been used, or when it can no longer be.
            if (signed || failed)
                && matches!(
                    self.phase,
                    Phase::Romm {
                        page: RommPage::SignIn,
                        ..
                    }
                )
            {
                self.phase = Phase::Romm {
                    page: RommPage::Main { cursor: 1 },
                    note: None,
                };
            }
            if listed || got {
                self.romm_on_card = match (&self.root, &self.romm_view.games) {
                    (Some(root), Some((_, games))) => games
                        .iter()
                        .filter(|g| g.on_card(root))
                        .map(|g| g.id)
                        .collect(),
                    _ => Default::default(),
                };
            }
            // Games fetched from RomM go on the shelves as they land, with any art they came with.
            if got {
                self.rescan();
            }
            let wifi_up = self.wifi_view.ip.is_some();
            if wifi_up && !self.romm_wifi_was_up {
                self.romm_sync_due = true;
            }
            self.romm_wifi_was_up = wifi_up;
            let awake = !matches!(self.phase, Phase::Doze { .. }) && wifi_up;
            if let Some(romm) = &self.romm {
                romm.set_awake(awake);
            }
            // Never while a game is out, as it would write its save over the one fetched.
            let idle = !matches!(
                self.phase,
                Phase::Inserting { .. }
                    | Phase::Playing { .. }
                    | Phase::Ejecting { .. }
                    | Phase::Polaroids { .. }
                    | Phase::Doze { .. }
            ) && self.pending_save.as_ref().is_none_or(|h| h.is_finished());
            if !self.romm_conf.syncs_saves() || self.state.syncthing {
                self.romm_sync_due = false;
            } else if self.romm_sync_due && awake && idle {
                self.romm_sync_due = false;
                if let Some(romm) = &self.romm {
                    romm.sync();
                }
            }
        }
        if let Some(rs) = &self.retroshelf {
            let next = rs.view();
            let linked = next.linked != self.retroshelf_view.linked;
            let synced = next.synced != self.retroshelf_view.synced;
            let failed = next.error.is_some() && next.error != self.retroshelf_view.error;
            self.retroshelf_view = next;
            if linked || synced {
                if let Some(root) = &self.root {
                    self.retroshelf_conf = crate::retroshelf::read(root);
                    if synced && self.active_play.is_none() {
                        self.playtime = PlaytimeStore::read(root);
                    }
                }
            }
            if (linked || failed)
                && matches!(
                    self.phase,
                    Phase::Retroshelf {
                        page: RetroshelfPage::SignIn,
                        ..
                    }
                )
            {
                self.phase = Phase::Retroshelf {
                    page: RetroshelfPage::Main { cursor: 0 },
                    note: None,
                };
            }
            let wifi_up = self.wifi_view.ip.is_some();
            if wifi_up && !self.romm_wifi_was_up {
                self.romm_sync_due = true;
            }
            self.romm_wifi_was_up = wifi_up;
            let awake = !matches!(self.phase, Phase::Doze { .. }) && wifi_up;
            rs.set_awake(awake);
            let idle = !matches!(
                self.phase,
                Phase::Inserting { .. }
                    | Phase::Playing { .. }
                    | Phase::Ejecting { .. }
                    | Phase::Polaroids { .. }
                    | Phase::Doze { .. }
            );
            if !self.retroshelf_conf.linked() || self.playtime.pending_count() == 0 {
                self.retroshelf_sync_due = false;
            } else if self.retroshelf_sync_due && awake && idle {
                self.retroshelf_sync_due = false;
                rs.sync();
            }
        }
        if let Some(scraper) = &self.esrb_scraper {
            let next = scraper.view();
            if next.rated != self.esrb_view.rated || (self.esrb_view.running && !next.running) {
                if let Some(root) = &self.root {
                    self.esrb = read_esrb_map(root);
                    if self.kiosk.active {
                        self.apply_kiosk_filter();
                    }
                }
            }
            self.esrb_view = next;
        }
        if let Some(services) = &self.services {
            self.services_view = services.view();
            // The code goes once it has been used, or when there is no longer one to show.
            if matches!(self.phase, Phase::TailscaleLogin)
                && !matches!(self.services_view.tailnet, Tailnet::SignIn(_))
            {
                self.phase = Phase::Services {
                    cursor: ServiceRow::Tailscale as usize,
                    note: None,
                };
            }
            if matches!(self.phase, Phase::SyncthingId) && self.services_view.syncthing_id.is_none()
            {
                self.phase = Phase::Services {
                    cursor: ServiceRow::Syncthing as usize,
                    note: None,
                };
            }
            // Games Syncthing brings go on the shelves as they land.
            if self.services_view.synced != self.synced_seen {
                self.synced_seen = self.services_view.synced;
                self.rescan();
            }
        }
        self.take_rescan();
        self.letters_timers();
        self.play_hold();
        self.hide_hold();
        self.repeat_held_dir();
        let offer = self.undo_label();
        if let Some(p) = &mut self.polaroids {
            p.set_undo(offer);
        }
        self.find_art_asleep();
        let activity = crate::idle::Activity {
            link: self.link_active(),
            powering_off: self.shutting_down(),
            asleep: matches!(self.phase, Phase::Doze { .. }),
            video: self.apps.as_ref().is_some_and(|apps| matches!(apps.screen(), Some(crate::apps::Screen::Video(v)) if v.error.is_none() && !v.paused() && !v.ended())),
            music: self.music.as_ref().is_some_and(Music::is_playing),
            casting: self.cast_view.casting.is_some(),
            downloading: [Part::Unslot, Part::BaseOs]
                .into_iter()
                .any(|p| self.updates_view.track(p).is_some_and(|t| t.stage.fetching()))
                || self.cores_view.downloading.is_some()
                || !self.cores_view.queued.is_empty(),
        };
        if self.idle.tick(self.now(), self.state.sleep_after, activity) {
            self.doze();
        }
        if matches!(self.phase, Phase::Doze { .. }) && self.finding_art_asleep() {
            self.dozed_at = self.now();
        }
        if self.doze_expired() {
            self.on_doze_timeout();
        }
        if self.now() >= self.autosave_at {
            self.autosave();
        }
        if self.now() >= self.card_check_at {
            self.card_check_at = self.now() + CARD_CHECK_MS;
            self.card_read_only = self.power.as_ref().is_some_and(|p| p.card_read_only());
        }
        let failing = self.card_writes.failing() || self.card_read_only;
        if failing != self.hud.alarmed() {
            eprintln!(
                "slot: card: alarm {} (read-only {})",
                if failing { "on" } else { "off" },
                self.card_read_only
            );
            self.log_card(failing);
        }
        self.hud.set_alarm(failing, self.now());
        if self.now() >= self.battery_at {
            self.battery_at = self.now() + BATTERY_POLL_MS;
            self.battery = self.power.as_ref().and_then(|p| p.battery());
            if let Some(b) = self.battery {
                self.on_battery(b);
            }
        }
        if self.now() >= self.headphones_at {
            self.headphones_at = self.now() + HEADPHONES_POLL_MS;
            let on = self.power.as_ref().is_some_and(|p| p.headphones());
            if on != self.headphones {
                self.headphones = on;
                self.hud.set_headphones(on);
                let now = self.now();
                self.hud
                    .show(HudKind::Volume, self.output_volume(), self.muted(), now);
            }
        }
        if self.now() >= self.charge_at {
            self.charge_at = self.now() + CHARGE_POLL_MS;
            if let (Some(power), Some(b)) = (self.power.as_ref(), self.battery.as_mut()) {
                b.charge = power.charge();
            }
            let state = self.led_state();
            self.set_led(state);
        }
        if let Some(GameMenu::Linked {
            since,
            opened: false,
            ..
        }) = self.game_menu
        {
            if self.now().saturating_sub(since) >= LINKED_HOLD_MS {
                self.game_menu = None;
            }
        }
        if let Some(GameMenu::Unplug { since, .. }) = self.game_menu {
            if self.now().saturating_sub(since) >= UNPLUG_HOLD_MS {
                self.game_menu = None;
            }
        }
        if let Some(at) = self.link.as_ref().and_then(|s| s.lost_at) {
            if self.now().saturating_sub(at) >= LINK_LOST_MS {
                self.end_link();
            }
        }
    }

    pub fn led_state(&self) -> LedState {
        let Some(b) = self.battery else {
            return LedState::Running;
        };
        match b.charge {
            Charge::Charging => LedState::Charging,
            Charge::Full => LedState::Charged,
            _ if b.percent <= BATTERY_LOW => LedState::Low,
            _ => LedState::Running,
        }
    }

    fn set_led(&mut self, state: LedState) {
        if self.shutting_down() && state != LedState::Off {
            return;
        }
        if self.last_led == Some(state) {
            return;
        }
        self.last_led = Some(state);
        if let Some(power) = self.power.as_mut() {
            power.set_led(state);
        }
    }

    fn cart_allowed(&self, platform: Platform, stem: &str) -> bool {
        if !self.state.show_hidden && self.hidden_keys.contains(&(platform, stem.to_string())) {
            return false;
        }
        if !self.kiosk.active {
            return true;
        }
        if platform == Platform::Apps && crate::apps::built_in(stem) {
            // Files walks the whole card and runs any script on it as a port, and Browser opens the
            // whole web, so a kiosk has neither.
            return ![crate::apps::FILES, crate::apps::BROWSER].contains(&stem)
                && self.kiosk.allows_platform(Platform::Apps)
                && !self
                    .kiosk
                    .blocked_games
                    .contains(&(Platform::Apps, stem.to_string()));
        }
        // A port is held to the same rules as a game, as an unrated one.
        let rating = self.esrb.get(&(platform, stem.to_string())).copied();
        self.kiosk.allows_game(platform, stem, rating)
    }

    fn save_kiosk(&self) {
        let Some(root) = &self.root else {
            return;
        };
        if let Err(e) = write_kiosk_config(root, &self.kiosk) {
            eprintln!("slot: kiosk.conf: {e}");
        }
    }

    fn apply_kiosk_filter(&mut self) {
        let shelf_at = self.shelf_at;
        let visible: Vec<Cart> = self
            .all_carts
            .iter()
            .filter(|c| self.cart_allowed(c.platform, &c.stem))
            .cloned()
            .collect();
        for (at, (rack, fresh)) in shelves_of(visible).into_iter().enumerate() {
            if rack.platform().is_none() {
                continue;
            }
            let shelf = &self.shelves[at].1;
            let (was, picked) = (
                shelf.index,
                shelf.carts.get(shelf.index).map(|c| c.rom.clone()),
            );
            if !self.restock(at, fresh.carts) {
                continue;
            }
            let shelf = &mut self.shelves[at].1;
            let i = picked
                .and_then(|rom| shelf.carts.iter().position(|c| c.rom == rom))
                .unwrap_or_else(|| was.min(shelf.carts.len().saturating_sub(1)));
            shelf.select(i);
        }
        self.restock_recents();
        self.restock_favorites();
        if !self.shelf_visible(self.shelf_at) {
            if let Some(at) = self.next_shelf(1) {
                self.shelf_at = at;
            }
        }
        if self.shelf_at != shelf_at {
            self.shelf_platform = slot_ui::Printed::default();
            self.slot_letter = None;
            self.slot_name = SlotName::Waiting;
        }
    }

    fn open_kiosk_unlock(&mut self) {
        let (layout, title) = match self.kiosk.auth {
            KioskAuth::Pin => (KeyLayout::Numeric, "Enter Kiosk PIN"),
            KioskAuth::Password => (KeyLayout::General, "Enter Kiosk Password"),
        };
        self.phase = Phase::Keyboard {
            keys: Keyboard::new(layout, title, None, "").masked(),
            typing: Typing::KioskUnlock,
            cursor: 0,
        };
        self.shelf_mut().release_hold();
        self.play_held = None;
    }

    fn open_kiosk_secret(&mut self, activate: bool, cursor: usize) {
        let (layout, title, sub) = match self.kiosk.auth {
            KioskAuth::Pin => (KeyLayout::Numeric, "Set Kiosk PIN", "4-12 digits"),
            KioskAuth::Password => (KeyLayout::General, "Set Kiosk Password", "1-64 characters"),
        };
        self.phase = Phase::Keyboard {
            keys: Keyboard::new(layout, title, Some(sub), "").masked(),
            typing: Typing::KioskSetSecret { activate },
            cursor,
        };
    }

    fn kiosk_list_page(&self, page: KioskPage) -> ListPage {
        match page {
            KioskPage::Main { cursor } => kiosk::main_page(&self.kiosk, &self.esrb_view, cursor),
            KioskPage::Systems { cursor } => kiosk::systems_page(&self.kiosk, cursor),
            KioskPage::GameSystems { cursor } => {
                kiosk::game_systems_page(&self.all_carts, &self.kiosk, cursor)
            }
            KioskPage::Games { platform, cursor } => kiosk::games_page(
                &self.all_carts,
                &self.kiosk,
                &self.esrb,
                &self.esrb_manual,
                platform,
                cursor,
            ),
        }
    }

    fn kiosk_input(&mut self, page: KioskPage, action: Action) {
        match page {
            KioskPage::Main { cursor } => {
                let n = KioskMainRow::ALL.len();
                let cursor = cursor.min(n - 1);
                match action {
                    Action::GbaDown(Btn::Up) => {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::Main {
                                cursor: (cursor + n - 1) % n,
                            },
                        };
                    }
                    Action::GbaDown(Btn::Down) => {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::Main {
                                cursor: (cursor + 1) % n,
                            },
                        };
                    }
                    Action::GbaDown(Btn::B) | Action::QuickMenu => {
                        self.phase = Phase::QuickMenu {
                            row: QuickRow::Kiosk,
                        };
                    }
                    Action::GbaDown(Btn::Left)
                    | Action::ShelfLeft
                    | Action::GbaDown(Btn::Right)
                    | Action::ShelfRight
                    | Action::GbaDown(Btn::A) => {
                        let right =
                            !matches!(action, Action::GbaDown(Btn::Left) | Action::ShelfLeft);
                        let activate = action == Action::GbaDown(Btn::A);
                        match KioskMainRow::ALL[cursor] {
                            KioskMainRow::Toggle if activate => {
                                if self.kiosk.secret.is_empty() {
                                    self.open_kiosk_secret(true, cursor);
                                } else {
                                    self.kiosk.active = true;
                                    self.save_kiosk();
                                    self.apply_kiosk_filter();
                                    self.phase = Phase::Shelf;
                                }
                            }
                            KioskMainRow::Auth => {
                                self.kiosk.auth = self.kiosk.auth.toggle();
                                if self.kiosk.auth == KioskAuth::Pin
                                    && kiosk::valid_secret(KioskAuth::Pin, &self.kiosk.secret)
                                        .is_err()
                                {
                                    self.kiosk.secret.clear();
                                }
                                self.save_kiosk();
                            }
                            KioskMainRow::Secret if activate => {
                                self.open_kiosk_secret(false, cursor);
                            }
                            KioskMainRow::EsrbCap => {
                                self.kiosk.esrb_cap = self.kiosk.esrb_cap.step(right);
                                self.save_kiosk();
                            }
                            KioskMainRow::Systems if activate => {
                                self.phase = Phase::Kiosk {
                                    page: KioskPage::Systems { cursor: 0 },
                                };
                            }
                            KioskMainRow::Systems => {
                                self.kiosk.restrict_systems = !self.kiosk.restrict_systems;
                                self.save_kiosk();
                            }
                            KioskMainRow::Games if activate => {
                                self.phase = Phase::Kiosk {
                                    page: KioskPage::GameSystems { cursor: 0 },
                                };
                            }
                            KioskMainRow::ScrapeEsrb if activate => {
                                if let Some(scraper) = &self.esrb_scraper {
                                    scraper.fetch(self.all_carts.clone(), self.esrb.clone());
                                    self.esrb_view = scraper.view();
                                }
                            }
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
            KioskPage::Systems { cursor } => {
                let n = Platform::ALL.len();
                let cursor = cursor.min(n - 1);
                match action {
                    Action::GbaDown(Btn::Up) => {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::Systems {
                                cursor: (cursor + n - 1) % n,
                            },
                        };
                    }
                    Action::GbaDown(Btn::Down) => {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::Systems {
                                cursor: (cursor + 1) % n,
                            },
                        };
                    }
                    Action::GbaDown(Btn::B) | Action::QuickMenu => {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::Main {
                                cursor: KioskMainRow::Systems as usize,
                            },
                        };
                    }
                    Action::GbaDown(Btn::A) => {
                        let p = Platform::ALL[cursor];
                        if !self.kiosk.allowed_systems.remove(&p) {
                            self.kiosk.allowed_systems.insert(p);
                        }
                        self.kiosk.restrict_systems = true;
                        self.save_kiosk();
                    }
                    Action::GbaDown(Btn::Y) => {
                        if self.kiosk.allowed_systems.len() == Platform::ALL.len() {
                            self.kiosk.allowed_systems.clear();
                        } else {
                            self.kiosk.allowed_systems.extend(Platform::ALL);
                        }
                        self.kiosk.restrict_systems = true;
                        self.save_kiosk();
                    }
                    _ => {}
                }
            }
            KioskPage::GameSystems { cursor } => {
                let systems = kiosk::systems_with_games(&self.all_carts);
                if systems.is_empty() {
                    if matches!(action, Action::GbaDown(Btn::B) | Action::QuickMenu) {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::Main {
                                cursor: KioskMainRow::Games as usize,
                            },
                        };
                    }
                    return;
                }
                let n = systems.len();
                let cursor = cursor.min(n - 1);
                match action {
                    Action::GbaDown(Btn::Up) => {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::GameSystems {
                                cursor: (cursor + n - 1) % n,
                            },
                        };
                    }
                    Action::GbaDown(Btn::Down) => {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::GameSystems {
                                cursor: (cursor + 1) % n,
                            },
                        };
                    }
                    Action::GbaDown(Btn::B) | Action::QuickMenu => {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::Main {
                                cursor: KioskMainRow::Games as usize,
                            },
                        };
                    }
                    Action::GbaDown(Btn::X) => {
                        self.kiosk.whitelist_games = !self.kiosk.whitelist_games;
                        self.save_kiosk();
                    }
                    Action::GbaDown(Btn::A) => {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::Games {
                                platform: systems[cursor],
                                cursor: 0,
                            },
                        };
                    }
                    _ => {}
                }
            }
            KioskPage::Games { platform, cursor } => {
                let stems: Vec<String> = kiosk::carts_on(&self.all_carts, platform)
                    .into_iter()
                    .map(|c| c.stem.clone())
                    .collect();
                if stems.is_empty() {
                    if matches!(action, Action::GbaDown(Btn::B) | Action::QuickMenu) {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::GameSystems { cursor: 0 },
                        };
                    }
                    return;
                }
                let n = stems.len();
                let cursor = cursor.min(n - 1);
                match action {
                    Action::GbaDown(Btn::Up) => {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::Games {
                                platform,
                                cursor: (cursor + n - 1) % n,
                            },
                        };
                    }
                    Action::GbaDown(Btn::Down) => {
                        self.phase = Phase::Kiosk {
                            page: KioskPage::Games {
                                platform,
                                cursor: (cursor + 1) % n,
                            },
                        };
                    }
                    Action::GbaDown(Btn::B) | Action::QuickMenu => {
                        let back = kiosk::systems_with_games(&self.all_carts)
                            .iter()
                            .position(|p| *p == platform)
                            .unwrap_or(0);
                        self.phase = Phase::Kiosk {
                            page: KioskPage::GameSystems { cursor: back },
                        };
                    }
                    Action::GbaDown(Btn::X) => {
                        self.kiosk.whitelist_games = !self.kiosk.whitelist_games;
                        self.save_kiosk();
                    }
                    Action::GbaDown(Btn::A) => {
                        let stem = &stems[cursor];
                        let next = self.kiosk.game_rule(platform, stem).next();
                        self.kiosk.set_game_rule(platform, stem, next);
                        self.save_kiosk();
                    }
                    Action::GbaDown(Btn::Left)
                    | Action::ShelfLeft
                    | Action::GbaDown(Btn::Right)
                    | Action::ShelfRight => {
                        let right =
                            matches!(action, Action::GbaDown(Btn::Right) | Action::ShelfRight);
                        let stem = &stems[cursor];
                        let key = (platform, stem.clone());
                        let current = self.esrb.get(&key).copied();
                        let next = Esrb::next_manual(current, right);
                        if let Some(root) = &self.root {
                            if let Err(e) = write_manual_esrb(root, platform, stem, next) {
                                eprintln!("slot: esrb_manual.txt: {e}");
                            } else {
                                self.esrb_manual = read_manual_esrb_map(root);
                                self.esrb = read_esrb_map(root);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    fn open_trophy_room(&mut self) {
        let user = self
            .root
            .as_deref()
            .and_then(crate::cheevos::account)
            .map(|a| a.user);
        let state = crate::trophies::TrophyState::load(
            self.root.as_deref(),
            user.as_deref(),
            self.all_carts.clone(),
        );
        let carts = state.carousel_carts();
        self.orphaned.extend(self.trophy_shelf.restock(carts));
        self.phase = Phase::Trophies(state);
    }

    /// The carousel of the scope's games, rebuilt when the scope or the game set changes. The
    /// cart in hand stays in hand while the new scope still holds it.
    fn rebuild_trophy_carousel(&mut self) {
        let Phase::Trophies(t) = &self.phase else {
            return;
        };
        let at = self.trophy_shelf.index;
        let held = self
            .trophy_shelf
            .carts
            .get(at)
            .map(|c| (c.platform, c.stem.clone()));
        let carts = t.carousel_carts();
        self.orphaned.extend(self.trophy_shelf.restock(carts));
        let n = self.trophy_shelf.carts.len();
        if n > 0 {
            let pick = held
                .and_then(|(platform, stem)| {
                    self.trophy_shelf
                        .carts
                        .iter()
                        .position(|c| c.platform == platform && c.stem == stem)
                })
                .unwrap_or(0);
            self.trophy_shelf.select(pick);
        }
    }

    /// What the room writes under what is in hand, once it is up: the carousel of games after it
    /// has come up from behind the slot's front, a trophy carousel at once.
    fn trophy_labels(&self) -> Option<crate::trophies::TrophyLabels> {
        let Phase::Trophies(t) = &self.phase else {
            return None;
        };
        if t.picker.is_some() || (self.on_trophy_carousel() && !t.rising()) {
            return None;
        }
        Some(t.labels(self.trophy_shelf.index))
    }

    /// Whether the room's carousel of games is what the phase is, rather than a trophy carousel.
    fn on_trophy_carousel(&self) -> bool {
        matches!(&self.phase, Phase::Trophies(t) if matches!(t.mode, crate::trophies::TrophyViewMode::Games) && t.picker.is_none())
    }

    pub fn in_trophy_room(&self) -> bool {
        matches!(&self.phase, Phase::Trophies(t) if t.picker.is_none())
    }

    pub fn set_trophy_textures(&mut self, tex: Option<slot_ui::TrophyTextures>) {
        self.trophy_textures = tex;
    }

    fn trophies_input(&mut self, action: Action) {
        let root = self.root.clone();
        // The way in is watched, not acted on: a press settles it to the room it is going to,
        // and Menu leaves as it would from the room.
        if let Phase::Trophies(t) = &mut self.phase {
            if t.intro != crate::trophies::TrophyIntro::Done
                && t.picker.is_none()
                && !matches!(action, Action::GbaUp(_))
            {
                t.settle();
                if action == Action::QuickMenu {
                    self.phase = Phase::QuickMenu {
                        row: QuickRow::TrophyRoom,
                    };
                }
                return;
            }
        }
        if self.on_trophy_carousel() {
            self.carousel_input(action);
            self.sync_trophy_carousel();
            return;
        }
        let Phase::Trophies(t) = &mut self.phase else {
            return;
        };
        if !t.input(root.as_deref(), action) {
            self.phase = Phase::QuickMenu {
                row: QuickRow::TrophyRoom,
            };
        }
        self.sync_trophy_carousel();
    }

    /// The room's carousel takes the shelf's own keys.
    fn carousel_input(&mut self, action: Action) {
        let Phase::Trophies(t) = &mut self.phase else {
            return;
        };
        let n = self.trophy_shelf.carts.len();
        match action {
            Action::GbaDown(Btn::Left) | Action::ShelfLeft => self.trophy_shelf.left(),
            Action::GbaDown(Btn::Right) | Action::ShelfRight => self.trophy_shelf.right(),
            Action::GbaDown(Btn::L1) if n > 0 => {
                let at = (self.trophy_shelf.index + n - 4) % n;
                self.trophy_shelf.select(at);
            }
            Action::GbaDown(Btn::R1) if n > 0 => {
                let at = (self.trophy_shelf.index + 4) % n;
                self.trophy_shelf.select(at);
            }
            Action::GbaDown(Btn::A) if n > 0 => {
                let picked = self.trophy_shelf.index;
                t.drill(picked);
            }
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.phase = Phase::QuickMenu {
                    row: QuickRow::TrophyRoom,
                };
            }
            Action::GbaDown(Btn::X) => {
                t.cycle_scope();
            }
            Action::GbaDown(Btn::Y) => {
                t.y_action();
            }
            Action::GbaDown(Btn::Start) => t.all_trophies(),
            Action::GbaDown(Btn::Select) => t.open_set(),
            _ => {}
        }
    }

    /// Rebuilds the carousel when the scope or the game set has changed it.
    fn sync_trophy_carousel(&mut self) {
        if !self.on_trophy_carousel() {
            return;
        }
        let Phase::Trophies(t) = &self.phase else {
            return;
        };
        let carts = t.carousel_carts();
        let same = carts.len() == self.trophy_shelf.carts.len()
            && carts
                .iter()
                .zip(&self.trophy_shelf.carts)
                .all(|(a, b)| a.platform == b.platform && a.stem == b.stem);
        if same {
            return;
        }
        self.rebuild_trophy_carousel();
    }

    fn restock_recents(&mut self) {
        let carts: Vec<Cart> = match self.state.show_recents {
            true => self
                .state
                .recents
                .iter()
                .filter(|r| self.cart_allowed(r.platform, &r.stem))
                .filter_map(|r| {
                    self.carts()
                        .find(|c| c.platform == r.platform && c.stem == r.stem)
                })
                .cloned()
                .collect(),
            false => Vec::new(),
        };
        self.restock(RECENTS_AT, carts);
        self.mark_stars();
    }

    fn restock_favorites(&mut self) {
        let mut carts: Vec<Cart> = self
            .carts()
            .filter(|c| self.cart_allowed(c.platform, &c.stem))
            .filter(|c| self.state.is_favorite(c.platform, &c.stem))
            .cloned()
            .collect();
        carts.sort_by(|a, b| {
            (slot_store::sort_key(&a.stem), a.platform as u8)
                .cmp(&(slot_store::sort_key(&b.stem), b.platform as u8))
        });
        let index = self.shelves[FAVORITES_AT].1.index;
        self.restock(FAVORITES_AT, carts);
        let shelf = &mut self.shelves[FAVORITES_AT].1;
        if self.shelf_at == FAVORITES_AT && !shelf.carts.is_empty() {
            shelf.select(index.min(shelf.carts.len() - 1));
        }
        self.mark_stars();
    }

    /// Whether the shelf's carts changed.
    fn restock(&mut self, at: usize, carts: Vec<Cart>) -> bool {
        let stocked = &self.shelves[at].1.carts;
        if stocked.len() == carts.len()
            && stocked
                .iter()
                .zip(&carts)
                .all(|(a, b)| a.platform == b.platform && a.stem == b.stem)
        {
            return false;
        }
        let old = self.shelves[at].1.restock(carts);
        self.orphaned.extend(old);
        let empty = !self.shelf_visible(at);
        if self.shelf_at == at && empty {
            self.shelf_at = self.next_shelf(1).unwrap_or(0);
        }
        true
    }

    /// Looks through the card's games again, on a thread of its own.
    fn rescan(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        if let Rescan::Running(rx) | Rescan::Queued(rx) =
            std::mem::replace(&mut self.rescan, Rescan::Idle)
        {
            self.rescan = Rescan::Queued(rx);
            return;
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("slot-rescan".into())
            .spawn(move || {
                if let Ok(mut carts) = scan(&root) {
                    carts.extend(crate::apps::carts(&root));
                    let _ = tx.send(carts);
                }
            });
        match spawned {
            Ok(_) => self.rescan = Rescan::Running(rx),
            Err(e) => eprintln!("slot: rescan: {e}"),
        }
    }

    /// Puts what a rescan found on the shelves once the shelf is what is showing.
    fn take_rescan(&mut self) {
        if let Rescan::Running(rx) | Rescan::Queued(rx) = &self.rescan {
            let again = matches!(self.rescan, Rescan::Queued(_));
            let done = match rx.try_recv() {
                Ok(carts) => {
                    self.rescanned = Some(carts);
                    true
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => true,
                Err(std::sync::mpsc::TryRecvError::Empty) => false,
            };
            if done {
                self.rescan = Rescan::Idle;
                if again {
                    self.rescan();
                }
            }
        }
        if self.on_shelf() && self.letters.is_none() {
            if let Some(carts) = self.rescanned.take() {
                self.restock_games(carts);
            }
        }
    }

    /// Gives each system's shelf the games now on the card, each staying on the cart it was on.
    fn restock_games(&mut self, carts: Vec<Cart>) {
        // A rescan returns the apps too.
        self.all_carts = carts;
        self.refresh_hidden();
        self.apply_kiosk_filter();
    }

    /// The line at the top of the shelf: how far Syncthing has got while it fetches, else a new
    /// version of unslot or BaseOS until the Updates page has been seen.
    pub fn sync_text(&self) -> Option<String> {
        self.services_view
            .syncing
            .map(sync_line)
            .or_else(|| self.update_offer())
    }

    fn update_offer(&self) -> Option<String> {
        if self.update_seen {
            return None;
        }
        let v = &self.updates_view;
        v.parts()
            .into_iter()
            .filter(|p| !(v.going_back && *p == Part::Unslot))
            .find_map(|part| match &v.track(part)?.stage {
                Stage::Available(version) => Some(format!(
                    "{} {version} is out · SELECT to update",
                    part.name()
                )),
                _ => None,
            })
    }

    /// Once a start has the Wi-Fi up, looks for a new unslot and, with Auto-Update Cores on,
    /// for new builds of the cores on the card, and fetches those.
    fn check_online(&mut self) {
        let online = self.wifi_view.connected.is_some();
        if online && (!self.cheevos_online || self.now() >= self.cheevos_sync_at) {
            self.cheevos_sync_at = self.now().saturating_add(60_000);
            if let Some(root) = self.root.as_deref() {
                crate::cheevos::sync_in_background(root);
            }
        }
        self.cheevos_online = online;
        if !self.online_checked && self.wifi_view.connected.is_some() {
            self.online_checked = true;
            if self.updates_view.unslot.stage == Stage::Unchecked {
                self.with_updates(Updates::check);
            }
            self.baseos_auto = self.updates_view.baseos.is_some();
            if self.state.auto_cores && !self.cores_view.installed.is_empty() {
                self.cores_auto = true;
                self.with_cores(CoreDownloads::check);
            }
        }
        if self.baseos_auto {
            match self.updates_view.baseos.as_ref().map(|t| &t.stage) {
                Some(Stage::Unchecked | Stage::Checking) => {}
                Some(Stage::Available(version)) => {
                    eprintln!("slot: updates: fetching BaseOS {version}");
                    self.baseos_auto = false;
                    self.with_updates(|u| u.download(Part::BaseOs));
                }
                _ => self.baseos_auto = false,
            }
        }
        let v = &self.cores_view;
        if !self.cores_auto || v.checking || (v.listed.is_none() && v.error.is_none()) {
            return;
        }
        self.cores_auto = false;
        let outdated: Vec<Core> = v
            .installed
            .iter()
            .map(|(c, _)| *c)
            .filter(|c| v.outdated(*c))
            .collect();
        for core in outdated {
            eprintln!("slot: cores: updating {}", core.as_str());
            self.with_cores(|c| c.download(core));
        }
    }

    pub fn set_sync_face(&mut self, face: Option<(TexId, u32, u32)>) {
        self.sync_face = face;
    }

    /// The RetroAchievements account on the card, if one has signed in.
    pub fn cheevos_account(&self) -> Option<crate::cheevos::Account> {
        crate::cheevos::account(self.root.as_deref()?)
    }

    pub fn on_cheevo(&mut self, notice: &slot_cheevos::Notice) {
        eprintln!("slot: cheevos: {notice:?}");
        if *notice == slot_cheevos::Notice::Softcore {
            self.set_hardcore_game(false);
        }
        if let Some(mut line) = crate::cheevos::line(notice) {
            if self.hardcore() && matches!(notice, slot_cheevos::Notice::GameLoaded(Ok(_))) {
                line.push_str(" (Hardcore)");
            }
            self.cheevo_line(line);
        }
    }

    fn cheevo_line(&mut self, line: String) {
        if self.cheevo_lines.is_empty() {
            self.cheevo_since = self.now();
        }
        self.cheevo_lines.push_back(line);
    }

    /// The achievement line on screen now, if there is one.
    pub fn cheevo_text(&self) -> Option<String> {
        self.cheevo_lines.front().cloned()
    }

    pub fn show_fps(&self) -> bool {
        self.state.show_fps
    }

    pub fn set_fps_text(&mut self, line: Option<String>) {
        self.fps_text = line;
    }

    /// The FPS counter's line while a game is playing, if it is on.
    pub fn fps_text(&self) -> Option<String> {
        self.fps_text
            .clone()
            .filter(|_| matches!(self.phase, Phase::Playing { .. }))
    }

    pub fn set_fps_face(&mut self, face: Option<(TexId, u32, u32)>) {
        self.fps_face = face;
    }

    pub fn set_cheevo_face(&mut self, face: Option<(TexId, u32, u32)>) {
        self.cheevo_face = face;
    }

    fn poll_ra_sign_in(&mut self) {
        let Some(rx) = &self.ra_sign_in else {
            return;
        };
        let line = match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => return,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                "RetroAchievements did not sign you in".to_string()
            }
            Ok(Err(e)) => e,
            Ok(Ok(account)) => match self.root.as_deref() {
                Some(root) => match crate::cheevos::save_account(root, &account) {
                    Ok(()) => format!("Signed in to RetroAchievements as {}", account.user),
                    Err(e) => format!("Could not save the sign in: {e}"),
                },
                None => "No card to keep the sign in on".to_string(),
            },
        };
        self.ra_sign_in = None;
        // In place of the line saying it was signing in.
        self.cheevo_lines.clear();
        self.cheevo_line(line);
    }

    fn expire_cheevo(&mut self) {
        if !self.cheevo_lines.is_empty() && self.now() >= self.cheevo_since + CHEEVO_MS {
            self.cheevo_lines.pop_front();
            self.cheevo_since = self.now();
        }
    }

    /// Which of the card's games `Config/hidden.txt` lists.
    fn refresh_hidden(&mut self) {
        let Some(root) = &self.root else {
            return;
        };
        self.hidden_keys = self
            .all_carts
            .iter()
            .filter(|c| {
                slot_store::hidden_key(root, &c.rom).is_some_and(|key| self.hidden.contains(&key))
            })
            .map(|c| (c.platform, c.stem.clone()))
            .collect();
    }

    /// Hides the game in the slot, or with Show Hidden Games on, brings it back.
    fn toggle_hidden(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let Some(cart) = self.shelf().carts.get(self.shelf().index) else {
            return;
        };
        let Some(key) = slot_store::hidden_key(&root, &cart.rom) else {
            return;
        };
        self.hidden.toggle(&key);
        if let Err(e) = self.hidden.write(&root) {
            eprintln!("slot: hidden.txt: {e}");
        }
        self.refresh_hidden();
        self.apply_kiosk_filter();
    }

    /// Takes the slot to a game picked from every visible system's shelf, not the one picked last.
    fn random_game(&mut self) {
        let keys: Vec<(Platform, String)> = self
            .carts()
            .filter(|c| !self.state.is_shelf_hidden(c.platform) && c.platform != Platform::Apps)
            .map(|c| (c.platform, c.stem.clone()))
            .collect();
        let avoid = self
            .random_last
            .as_ref()
            .and_then(|last| keys.iter().position(|k| k == last));
        let Some(i) = self.random.pick(keys.len(), avoid) else {
            return self.refuse();
        };
        self.go_to_game(&keys[i]);
        self.random_last = Some(keys[i].clone());
    }

    fn toggle_favorite(&mut self) {
        let Some(cart) = self.shelf().carts.get(self.shelf().index) else {
            return;
        };
        let (platform, stem) = (cart.platform, cart.stem.clone());
        self.state.toggle_favorite(platform, &stem);
        let shelf_at = self.shelf_at;
        self.restock_favorites();
        if self.shelf_at != shelf_at {
            self.shelf_platform = slot_ui::Printed::default();
            self.slot_letter = None;
            self.slot_name = SlotName::Waiting;
        }
        self.persist();
    }

    fn record_cart(&mut self, cart: Option<String>) {
        let platform = self.seated_cart().map(|c| c.platform);
        if let (Some(stem), Some(platform)) = (&cart, platform) {
            let first = self.state.recents.first();
            if first.is_none_or(|r| r.platform != platform || r.stem != *stem) {
                let stem = stem.clone();
                self.state.played(platform, &stem);
                self.restock_recents();
                self.persist();
            }
        }
        if self.state.cart == cart && self.state.cart_platform == platform {
            return;
        }
        self.state.cart = cart;
        self.state.cart_platform = platform;
        self.persist();
    }

    fn persist(&self) {
        let Some(root) = &self.root else {
            return;
        };
        self.state_writer.flush();
        let written = write_slot_state(root, &self.state);
        if let Err(e) = &written {
            eprintln!("slot: slot.state: {e}");
        }
        self.card_writes.wrote("slot.state", &written);
    }

    fn persist_soon(&self) {
        if let Some(root) = &self.root {
            self.state_writer.save(root, &self.state);
        }
    }

    pub fn flush_state(&self) {
        self.state_writer.flush();
    }

    /// Waits on the flushes and card writes in flight, which eject, autosave and flush run on
    /// their own threads.
    pub fn join_writes(&mut self) {
        self.state_writer.flush();
        if let Some(h) = self.pending_save.take() {
            let _ = h.join();
        }
    }

    pub fn on_core_ready(&mut self) {
        let Phase::Inserting {
            cart, core_ready, ..
        } = &mut self.phase
        else {
            return;
        };
        *core_ready = true;
        let cart = cart.clone();
        self.retire_refused_resume(&cart);
    }

    fn retire_refused_resume(&mut self, stem: &str) {
        let Some(snapshot) = &self.snapshot else {
            return;
        };
        if snapshot.resume_trusted() {
            return;
        }
        if !self.named_core {
            return;
        }
        let Some(root) = &self.root else {
            return;
        };
        if let Some(h) = self.pending_save.take() {
            let _ = h.join();
        }
        let ring = StateRing::new(root, self.platform, self.core, stem);
        match ring.retire_resume(&format_stamp(self.wall_secs())) {
            Ok(Some(to)) => eprintln!(
                "slot: resume: {} refused this state, moved it to {}",
                self.core.as_str(),
                to.display()
            ),
            Ok(None) => {}
            Err(e) => eprintln!("slot: resume: could not move the refused state aside: {e}"),
        }
    }

    pub fn on_core_failed(&mut self) {
        let caught = self.seat();
        let Phase::Inserting { cart, .. } = &mut self.phase else {
            return;
        };
        let cart = std::mem::take(cart);
        self.refuse_out(cart, caught);
    }

    /// The core died under the game. Out the cart comes as an eject takes it, with the alert of
    /// one that wouldn't open and nothing saved: a dead core has no state to give, so the card's
    /// is left as it was. The alert's clock starts when the cart starts up, as a seated one's
    /// would, not with the hold, where the slot front hides it.
    pub fn on_core_died(&mut self) {
        let Phase::Playing { cart } = &mut self.phase else {
            return;
        };
        let cart = std::mem::take(cart);
        self.eject_overlay = match self.layout() {
            Layout::Framed => self.overlay_slide(),
            Layout::Native => 0.0,
        };
        self.close_game_overlays();
        self.end_link();
        self.close_game_menu();
        self.pending = None;
        self.refusal = None;
        self.phase = Phase::Ejecting {
            cart,
            t: -EJECT_HOLD_S,
        };
        self.refused_from = Some(0.0);
    }

    /// Says over the shelf why the cart just thrown out would not run.
    pub fn launch_failed(&mut self, why: String) {
        let Phase::Ejecting { cart, .. } = &self.phase else {
            return;
        };
        let title = self
            .shelf()
            .carts
            .iter()
            .find(|c| &c.stem == cart)
            .map_or_else(|| cart.clone(), slot_ui::label_text);
        eprintln!("slot: launch: {title} failed: {why}");
        self.launch_error = Some((title, why));
    }

    pub fn launch_error(&self) -> Option<&(String, String)> {
        self.launch_error.as_ref()
    }

    /// The panel saying why a game would not start: its text, style, and where each line goes,
    /// and the panel's box.
    fn launch_error_panel(&self) -> Option<(Vec<PanelLine>, [f32; 4])> {
        use crate::studio_view::Style;
        let (title, why) = self.launch_error.as_ref()?;
        if !matches!(self.phase, Phase::Shelf | Phase::Ejecting { .. }) {
            return None;
        }
        let canvas = self.canvas();
        let w = (canvas.w - 48.0).min(600.0);
        let chars = ((w - 48.0) / 8.0) as usize;
        let mut lines = vec![
            ("COULDN'T START THIS GAME".to_string(), Style::Heading, 34.0),
            (
                crate::studio_browser::ellipsize(title, chars),
                Style::Detail,
                28.0,
            ),
        ];
        for line in crate::studio_view::wrap(why, ((w - 48.0) / 11.5) as usize)
            .into_iter()
            .take(5)
        {
            lines.push((line, Style::Heading, 30.0));
        }
        lines.push(("Press any button".to_string(), Style::Detail, 30.0));
        let h = 36.0 + lines.iter().map(|l| l.2).sum::<f32>();
        let rect = [
            canvas.centred(w).round(),
            ((canvas.h - h) / 2.0).round(),
            w,
            h,
        ];
        Some((lines, rect))
    }

    pub fn launch_error_texts(&self) -> Vec<(String, crate::studio_view::Style)> {
        self.launch_error_panel()
            .map(|(lines, _)| lines.into_iter().map(|(t, s, _)| (t, s)).collect())
            .unwrap_or_default()
    }

    pub fn draw_launch_error(&self, out: &mut Vec<Draw>) {
        let Some((lines, [x, y, w, h])) = self.launch_error_panel() else {
            return;
        };
        let canvas = self.canvas();
        out.push(Draw::Rect {
            x: 0.0,
            y: 0.0,
            w: canvas.w,
            h: canvas.h,
            colour: [0.0, 0.0, 0.0, 0.55],
        });
        out.push(Draw::Rect {
            x: x - 4.0,
            y: y - 4.0,
            w: w + 8.0,
            h: h + 8.0,
            colour: [1.0, 1.0, 1.0, 0.95],
        });
        out.push(Draw::Rect {
            x,
            y,
            w,
            h,
            colour: [0.78, 0.08, 0.08, 1.0],
        });
        let mut ly = y + 18.0;
        let last = lines.len() - 1;
        for (i, (text, style, step)) in lines.into_iter().enumerate() {
            if let Some(&(tex, tw, th)) = self.studio_texts.get(&(text, style)) {
                let scale = if i == 0 { 1.3 } else { 1.0 };
                let (tw, th) = (tw as f32 * scale, th as f32 * scale);
                out.push(Draw::Tex {
                    x: (x + (w - tw) / 2.0).round(),
                    y: (ly + if i == last { 8.0 } else { 0.0 }).round(),
                    w: tw,
                    h: th,
                    tex,
                    alpha: if i == last { 0.85 } else { 1.0 },
                });
            }
            ly += step;
        }
    }

    fn refuse_out(&mut self, cart: String, caught: f32) {
        let t = (1.0 - caught) * EJECT_S;
        self.phase = Phase::Ejecting { cart, t };
        self.refused_from = Some(t);
    }

    pub fn refuse(&mut self) {
        self.refusal = Some(Refusal::started(self.now()));
        self.cue(Sfx::Error);
        self.buzz(BUZZ_REFUSE_MS, 0);
    }

    pub fn refusal_active(&self, now: Millis) -> bool {
        self.refusal.is_some_and(|r| r.active(now))
    }

    /// When into the insert its core may start: at once, but for a disc or a UMD, once it has
    /// spun and the screen has gone black.
    fn spawn_at(&self) -> f32 {
        let Phase::Inserting {
            cart,
            resumed: false,
            ..
        } = &self.phase
        else {
            return 0.0;
        };
        match self.shelf().find(cart) {
            Some((c, _, _)) if Media::of(c.platform).is_some_and(Media::spins) => {
                INSERT_S + SPIN_S + DARK_S
            }
            _ => 0.0,
        }
    }

    pub fn may_spawn_core(&self) -> bool {
        match &self.phase {
            Phase::Inserting { t, .. } => *t >= self.spawn_at(),
            _ => true,
        }
    }

    /// How far round the seated disc has turned, spinning up from when it seats.
    fn disc_turn(&self) -> f32 {
        let Phase::Inserting { t, .. } = &self.phase else {
            return 0.0;
        };
        if self.spawn_at() == 0.0 {
            return 0.0;
        }
        let s = (t - SEATED_AT).max(0.0);
        match s < SPIN_UP_S {
            true => SPIN_RAD_S * s * s / (2.0 * SPIN_UP_S),
            false => SPIN_RAD_S * (s - SPIN_UP_S / 2.0),
        }
    }

    /// How black the screen has gone over a disc's spin, ahead of its core starting.
    fn launch_dark(&self) -> f32 {
        let (Phase::Inserting { t, .. }, at) = (&self.phase, self.spawn_at()) else {
            return 0.0;
        };
        if at == 0.0 {
            return 0.0;
        }
        ((t - (at - DARK_S)) / DARK_S).clamp(0.0, 1.0)
    }

    fn black(&self, alpha: f32, out: &mut Vec<Draw>) {
        out.push(Draw::Rect {
            x: 0.0,
            y: 0.0,
            w: self.canvas().w,
            h: self.canvas().h,
            colour: [0.0, 0.0, 0.0, alpha],
        });
    }

    pub fn seat(&self) -> f32 {
        match &self.phase {
            Phase::Shelf => 0.0,
            Phase::Inserting { t, resumed, .. } => {
                if *resumed {
                    1.0
                } else {
                    (t / SEATED_AT).clamp(0.0, 1.0)
                }
            }
            Phase::Ejecting { t, .. } => 1.0 - (t / EJECT_S).clamp(0.0, 1.0),
            Phase::AppInserting { t, .. } => (t / SEATED_AT).clamp(0.0, 1.0),
            Phase::AppEjecting { t, .. } => 1.0 - (t / EJECT_S).clamp(0.0, 1.0),
            _ => 1.0,
        }
    }

    pub fn draw(&self, out: &mut Vec<Draw>) {
        if self.shutting_down() {
            out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w: self.canvas().w,
                h: self.canvas().h,
                colour: [0.0, 0.0, 0.0, 1.0],
            });
            let which = self
                .shutdown
                .map_or(PowerChoice::PowerOff, |(which, _)| which);
            if let Some((tex, w, h)) = self.shutdown_faces.get(which.index()).copied() {
                out.push(Draw::Tex {
                    x: self.canvas().centred(w as f32).floor(),
                    y: ((self.canvas().h - h as f32) / 2.0).floor(),
                    w: w as f32,
                    h: h as f32,
                    tex,
                    alpha: 1.0,
                });
            }
            return;
        }
        if self.studio.is_some() {
            self.draw_studio(out);
            self.hud.draw(self.canvas(), self.now(), out);
            return;
        }
        if self.studio_browser.is_some() && !matches!(self.phase, Phase::Keyboard { .. }) {
            self.draw_studio_browser(out);
            self.hud.draw(self.canvas(), self.now(), out);
            return;
        }
        if self.side.is_some() {
            self.draw_list_page_screen(out);
            return;
        }
        match &self.phase {
            Phase::SetClock {
                picker, from_menu, ..
            } => {
                let (line, hint) = match self.clock_faces {
                    Some((line, hint)) => (Some(line), Some(hint)),
                    None => (None, None),
                };
                let back = self.clock_back.filter(|_| *from_menu);
                picker.draw(self.canvas(), line, hint, back, out);
                return;
            }
            Phase::QuickMenu { .. } if self.controls.is_some() || self.shader_params.is_some() => {
                slot_ui::draw_menu_ground(self.canvas(), self.menu_ground(), out);
                if let Some((tex, w, h)) = self.page_face {
                    let canvas = self.canvas();
                    out.push(Draw::Tex {
                        x: canvas.centred(w as f32).round(),
                        y: ((canvas.h - h as f32) / 2.0).floor(),
                        w: w as f32,
                        h: h as f32,
                        tex,
                        alpha: 1.0,
                    });
                }
                return;
            }
            Phase::QuickMenu { row } => QuickMenu {
                row: *row,
                hidden: &self.hidden_rows(),
                values: QuickRow::ALL.map(|r| self.quick_value(r)),
                clock: self.quick_clock_faces,
                wallpaper: self.quick_wallpaper_faces,
                theme: self.quick_theme_faces,
                boot_logo: self.quick_boot_logo_faces,
                hostname: self.quick_hostname_faces,
                faces: self.quick_menu_faces.as_ref(),
                ground: self.menu_ground(),
                palette: None,
                bezels: self.quick_bezel_faces,
                bezel: None,
                shaders: self.quick_shader_faces,
                shader: None,
                over_game: false,
                footer_legends: true,
                footer_top: self.canvas().h,
                canvas: self.canvas(),
            }
            .draw(out),
            Phase::Shelf => {
                self.draw_background(out);
                if !self.shelf_visible(self.shelf_at) {
                    draw_empty_slot(self.canvas(), self.slot_faces, out);
                } else {
                    // The carts fade into the frosted wallpaper as the letters come up.
                    let letters = self.letters_level();
                    let shown = 1.0 - letters;
                    if shown > 0.0 {
                        self.shelf().draw_row(
                            self.canvas(),
                            None,
                            self.shelf_shake(),
                            0.0,
                            shown,
                            out,
                        );
                    }
                    slot_ui::draw_frost(self.canvas(), self.letter_frost, letters, out);
                    draw_empty_slot(self.canvas(), self.slot_faces, out);
                    draw_slot_name(
                        self.canvas(),
                        self.shelf_platform,
                        self.slot_name_alpha() * shown,
                        out,
                    );
                    slot_ui::draw_slot_title(
                        self.canvas(),
                        self.shelf_title,
                        self.title_alpha() * shown,
                        out,
                    );
                    if let (Some(picker), Some(faces)) = (&self.letters, &self.letter_faces) {
                        slot_ui::draw_letter_picker(self.canvas(), picker, faces, self.now(), out);
                    }
                }
                self.draw_tape(out);
                draw_footer(
                    self.canvas(),
                    self.gauge(),
                    self.bolt,
                    self.shelf_clock,
                    &self.net_icons(),
                    footer_ink(self.light()),
                    out,
                );
                if let Some((tex, w, h)) = self.sync_face {
                    let (w, h) = (w as f32, h as f32);
                    out.push(Draw::Tex {
                        x: self.canvas().centred(w).floor(),
                        y: ((slot_ui::PLATE_H - h) / 2.0).floor(),
                        w,
                        h,
                        tex,
                        alpha: 1.0,
                    });
                }
            }
            Phase::About => {
                slot_ui::draw_menu_ground(self.canvas(), self.menu_ground(), out);
                draw_flipping_sticker(
                    self.canvas(),
                    self.sticker_face,
                    self.about_face,
                    self.about_flip,
                    out,
                );
                self.draw_menu_footer(out);
                return;
            }
            Phase::Networks { .. }
            | Phase::Devices { .. }
            | Phase::Casting { .. }
            | Phase::Services { .. }
            | Phase::TailscaleLogin
            | Phase::SyncthingId
            | Phase::Upload { .. }
            | Phase::Updates { .. }
            | Phase::CoreDownloads { .. }
            | Phase::GameArt { .. }
            | Phase::Romm { .. }
            | Phase::Playtime { .. }
            | Phase::Retroshelf { .. }
            | Phase::Cores { .. }
            | Phase::Bios { .. }
            | Phase::Search { .. }
            | Phase::Info { .. }
            | Phase::Kiosk { .. } => {
                self.draw_list_page_screen(out);
                return;
            }
            Phase::Trophies(t) if t.picker.is_some() => {
                self.draw_list_page_screen(out);
                return;
            }
            Phase::Trophies(t) => {
                let Some(tex) = self.trophy_textures else {
                    slot_ui::draw_menu_ground(self.canvas(), self.menu_ground(), out);
                    return;
                };
                let canvas = self.canvas();
                if !matches!(t.mode, crate::trophies::TrophyViewMode::Games) {
                    let tiers = t.strip_tiers();
                    let row = slot_ui::trophy_strip_row(canvas, tiers.len(), t.scroll(), t.enter());
                    // The light stays where the trophy will stand, so they rise into it.
                    let focus = slot_ui::trophy_strip_row(canvas, tiers.len(), t.scroll(), 1.0)
                        .into_iter()
                        .min_by(|a, b| {
                            let (da, db) = (
                                (a.index as f32 - t.scroll()).abs(),
                                (b.index as f32 - t.scroll()).abs(),
                            );
                            da.total_cmp(&db)
                        })
                        .map(|p| (p.x, p.y, p.w, p.h));
                    self.draw_background(out);
                    slot_ui::draw_trophy_ground(canvas, self.menu_ground(), &tex, focus, 1.0, out);
                    slot_ui::draw_trophy_strip(&tex, &tiers, &row, out);
                    draw_empty_slot(canvas, self.slot_faces, out);
                    self.draw_trophy_labels(1.0, out);
                    self.draw_tape(out);
                    draw_footer(
                        canvas,
                        self.gauge(),
                        self.bolt,
                        self.shelf_clock,
                        &self.net_icons(),
                        footer_ink(self.light()),
                        out,
                    );
                    return;
                }
                let canvas = self.canvas();
                let (shelf, sink) = match t.rising() {
                    true => (
                        &self.trophy_shelf,
                        t.sink(self.trophy_shelf.size(self.trophy_shelf.index).1 as f32),
                    ),
                    false => (
                        self.shelf(),
                        t.sink(self.shelf().size(self.shelf().index).1 as f32),
                    ),
                };
                let focus = self
                    .trophy_shelf
                    .row(canvas, None, 0.0, 0.0)
                    .into_iter()
                    .find(|p| p.index == self.trophy_shelf.index)
                    .map(|p| (p.x, p.y, p.w, p.h));
                self.draw_background(out);
                if t.rising() {
                    slot_ui::draw_trophy_ground(
                        canvas,
                        self.menu_ground(),
                        &tex,
                        focus,
                        t.brass(),
                        out,
                    );
                }
                shelf.draw_row_at(canvas, None, 0.0, 0.0, 1.0, sink, out);
                draw_empty_slot(canvas, self.slot_faces, out);
                if t.rising() {
                    let games = t.carousel_games();
                    let badges: Vec<slot_ui::TrophyBadge> = self
                        .trophy_shelf
                        .row(canvas, None, 0.0, 0.0)
                        .into_iter()
                        .filter_map(|p| {
                            let game = games.get(p.index)?;
                            let scale = p.w / self.trophy_shelf.size(p.index).0 as f32;
                            Some(slot_ui::trophy_badge_over(
                                (p.x, p.y, p.w, p.h),
                                scale,
                                game.tier(),
                                p.index == self.trophy_shelf.index,
                                p.alpha,
                            ))
                        })
                        .collect();
                    slot_ui::draw_trophy_carousel(&tex, t.brass(), &badges, out);
                    self.draw_trophy_labels(t.brass(), out);
                } else {
                    draw_slot_name(canvas, self.shelf_platform, 1.0, out);
                    slot_ui::draw_slot_title(canvas, self.shelf_title, self.title_alpha(), out);
                }
                self.draw_tape(out);
                draw_footer(
                    canvas,
                    self.gauge(),
                    self.bolt,
                    self.shelf_clock,
                    &self.net_icons(),
                    footer_ink(self.light()),
                    out,
                );
                return;
            }
            Phase::Keyboard { keys, .. } => {
                let canvas = self.canvas();
                if let Some(tex) = &self.keyboard_tex {
                    draw_keyboard(canvas, self.menu_ground(), tex, keys, out);
                    if !keys.help() {
                        draw_empty_slot(canvas, self.slot_faces, out);
                        self.draw_tape(out);
                        draw_keyboard_legends(canvas, tex, out);
                    }
                } else {
                    slot_ui::draw_menu_ground(canvas, self.menu_ground(), out);
                    if !keys.help() {
                        draw_empty_slot(canvas, self.slot_faces, out);
                    }
                }
                return;
            }
            Phase::Apps => {
                self.draw_app_screen(out);
                return;
            }
            Phase::StickLed(_) => {
                if let Some((tex, w, h)) = self.page_face {
                    let canvas = self.canvas();
                    let (w, h) = (w as f32, h as f32);
                    out.push(Draw::Tex {
                        x: canvas.centred(w).round(),
                        y: ((canvas.h - h) / 2.0).round(),
                        w,
                        h,
                        tex,
                        alpha: 1.0,
                    });
                } else {
                    self.black(1.0, out);
                }
                return;
            }
            Phase::AppEjecting { .. } if self.app_power > 0.0 => {
                self.draw_app_screen(out);
                return;
            }
            Phase::AppInserting { cart, .. } | Phase::AppEjecting { cart, .. } => {
                self.draw_background(out);
                self.shelf()
                    .draw_row(self.canvas(), Some(cart), 0.0, self.seat(), 1.0, out);
                self.chrome(cart, 0.0, out);
            }
            Phase::Inserting { cart, resumed, .. } => {
                if !resumed {
                    self.draw_background(out);
                    self.shelf()
                        .draw_row(self.canvas(), Some(cart), 0.0, self.seat(), 1.0, out);
                }
                self.chrome(cart, 0.0, out);
                let dark = self.launch_dark();
                if dark > 0.0 {
                    self.black(dark, out);
                }
            }
            Phase::Playing { .. } if self.launched_dark && self.screen < 1.0 => {
                self.push_game(out);
                self.black(1.0 - self.screen, out);
            }
            Phase::Ejecting { .. }
                if self.framed_panel()
                    && (self.layout() == Layout::Framed || self.screen > 0.0) =>
            {
                self.draw_powering(out)
            }
            Phase::Playing { .. } if self.framed_panel() && self.screen < 1.0 => {
                self.draw_powering(out)
            }
            Phase::Ejecting { cart, .. } => {
                self.draw_background(out);
                self.shelf()
                    .draw_row(self.canvas(), Some(cart), 0.0, self.seat(), 1.0, out);
                self.chrome(cart, 0.0, out);
            }
            Phase::Playing { cart } if self.screen < 1.0 => {
                self.draw_background(out);
                self.chrome(cart, 0.0, out);
            }
            Phase::Playing { .. } => self.push_game(out),
            Phase::Polaroids { .. } => {
                self.push_game(out);
                if let Some(p) = &self.polaroids {
                    p.draw(self.gauge(), self.hud_bolt, self.shelf_clock, out);
                }
            }
            Phase::Doze { .. } => {
                out.push(Draw::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: self.canvas().w,
                    h: self.canvas().h,
                    colour: [0.0, 0.0, 0.0, 1.0],
                });
                return;
            }
        }
        if let (Some(row), Phase::Playing { .. }, true) =
            (self.in_game_menu_panel(), &self.phase, self.screen >= 1.0)
        {
            QuickMenu {
                row,
                hidden: &self.in_game_hidden(),
                values: QuickRow::ALL.map(|r| self.quick_value(r)),
                clock: None,
                wallpaper: None,
                theme: None,
                boot_logo: None,
                hostname: None,
                faces: self.quick_menu_faces.as_ref(),
                ground: None,
                palette: self.quick_palette_faces,
                bezels: [None; Platform::COUNT],
                bezel: self.quick_bezel_faces[self.playing_platform().index()],
                shaders: [None; Platform::COUNT],
                shader: self.quick_shader_faces[self.playing_platform().index()],
                over_game: true,
                footer_legends: false,
                footer_top: self.canvas().h - MOUTH_H + self.menu_footer_offset(),
                canvas: self.canvas(),
            }
            .draw(out);
            if row.page() != QuickRow::PLAY_SCREEN {
                slot_ui::draw_corners(
                    self.canvas(),
                    self.gauge(),
                    self.hud_bolt,
                    self.shelf_clock,
                    out,
                );
            }
        }
        if let (true, Phase::Playing { .. }, Some((tex, w, h))) =
            (self.game_page_open(), &self.phase, self.page_face)
        {
            slot_ui::draw_menu_ground(self.canvas(), self.menu_ground(), out);
            out.push(Draw::Tex {
                x: self.canvas().centred(w as f32).round(),
                y: ((self.canvas().h - h as f32) / 2.0).floor(),
                w: w as f32,
                h: h as f32,
                tex,
                alpha: 1.0,
            });
        }
        self.draw_menu_footer(out);
        self.draw_close_footer(out);
        if let Some(menu) = self.game_menu {
            self.draw_game_menu(menu, out);
        }
        self.hud.draw(self.canvas(), self.now(), out);
        self.draw_cheevo(out);
        self.draw_fps(out);
    }

    /// The FPS counter, small in the top left corner over the game.
    fn draw_fps(&self, out: &mut Vec<Draw>) {
        if let (Phase::Playing { .. }, Some((tex, w, h))) = (&self.phase, self.fps_face) {
            out.push(Draw::Tex {
                x: 8.0,
                y: 8.0,
                w: w as f32,
                h: h as f32,
                tex,
                alpha: 1.0,
            });
        }
    }

    fn draw_cheevo(&self, out: &mut Vec<Draw>) {
        if let Some((tex, w, h)) = self.cheevo_face {
            let (w, h) = (w as f32, h as f32);
            let shown = self.now().saturating_sub(self.cheevo_since);
            let left = CHEEVO_MS.saturating_sub(shown);
            let alpha = (shown.min(left) as f32 / CHEEVO_FADE_MS as f32).min(1.0);
            out.push(Draw::Tex {
                x: self.canvas().centred(w).floor(),
                y: 12.0,
                w,
                h,
                tex,
                alpha,
            });
        }
    }

    pub fn screen_shake(&self) -> f32 {
        self.shake_at(self.now())
    }

    pub fn shake_at(&self, now: Millis) -> f32 {
        self.shake_when(matches!(self.phase, Phase::Playing { .. }), now)
    }

    pub fn shelf_shake(&self) -> f32 {
        self.shake_when(self.on_shelf(), self.now())
    }

    fn shake_when(&self, mine: bool, now: Millis) -> f32 {
        if !mine {
            return 0.0;
        }
        self.refusal.map_or(0.0, |r| r.offset(now))
    }

    /// A built-in app's screen over the whole canvas: coming on over its seated cart as a
    /// game's does, and going off again before the cart comes out.
    fn draw_app_screen(&self, out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        let power = self.app_power;
        if power < 1.0 {
            self.draw_background(out);
            self.shelf()
                .draw_row(canvas, Some(&self.app_cart), 0.0, 1.0, 1.0, out);
            self.chrome(&self.app_cart, 0.0, out);
        } else {
            self.black(1.0, out);
        }
        let Some((tex, w, h)) = self.page_face.filter(|_| power > 0.0) else {
            return;
        };
        let w = w as f32 * slot_gfx::screen_width(power);
        let h = h as f32 * slot_gfx::screen_scale(power);
        let (x, y) = (canvas.centred(w).round(), ((canvas.h - h) / 2.0).round());
        out.push(Draw::Tex {
            x,
            y,
            w,
            h,
            tex,
            alpha: 1.0,
        });
        let flash = (slot_gfx::screen_brightness(power) - 1.0).min(1.0);
        if flash > 0.0 {
            out.push(Draw::Rect {
                x,
                y,
                w,
                h,
                colour: [1.0, 1.0, 1.0, flash],
            });
        }
    }

    fn draw_tape(&self, out: &mut Vec<Draw>) {
        if let Some(tape) = self.dev_tape {
            draw_dev_tape(self.canvas(), tape, out);
        }
    }

    fn draw_list_page_screen(&self, out: &mut Vec<Draw>) {
        slot_ui::draw_menu_ground(self.canvas(), self.menu_ground(), out);
        self.draw_tape(out);
        if let Some((tex, w, h)) = self.page_face {
            let canvas = self.canvas();
            let at = (
                canvas.centred(w as f32).round(),
                ((canvas.h - h as f32) / 2.0).floor(),
            );
            out.push(Draw::Tex {
                x: at.0,
                y: at.1,
                w: w as f32,
                h: h as f32,
                tex,
                alpha: 1.0,
            });
            if let (Phase::Updates { cursor }, None) = (&self.phase, &self.side) {
                self.draw_update_throbber(at, *cursor, out);
            }
        }
    }

    /// The throbber on the row of a download being verified, which has no count to show.
    fn draw_update_throbber(&self, page: (f32, f32), cursor: usize, out: &mut Vec<Draw>) {
        let v = &self.updates_view;
        if self.server_warning().is_some() {
            return;
        }
        let rows = || {
            [Part::Unslot, Part::BaseOs]
                .into_iter()
                .filter_map(|p| v.track(p))
        };
        let n = rows().count() + 1;
        for (row, t) in rows().enumerate() {
            if let Stage::Verifying(_) = t.stage {
                let cursor = cursor.min(n - 1);
                slot_ui::draw_row_throbber(page, (n, cursor, row), self.now(), out);
            }
        }
    }

    fn push_game(&self, out: &mut Vec<Draw>) {
        if self.game_visible() {
            out.push(Draw::Game);
        }
    }

    fn draw_menu_footer(&self, out: &mut Vec<Draw>) {
        let carousel = matches!(self.phase, Phase::QuickMenu { .. } | Phase::About);
        let dy = if carousel {
            0.0
        } else {
            self.menu_footer_offset()
        };
        let start = out.len();
        let row = match &self.phase {
            Phase::Playing { cart } if self.footer > 0.0 => {
                self.draw_seated_mouth(cart, out);
                self.draw_tape(out);
                self.in_game_menu_shown().or(self.footer_row)
            }
            // The carousel menu is not a game, so the mouth stays empty, in the
            // same place the shelf already had it.
            Phase::QuickMenu { row } => {
                draw_empty_slot(self.canvas(), self.slot_faces, out);
                self.draw_tape(out);
                Some(*row)
            }
            Phase::About => {
                draw_empty_slot(self.canvas(), self.slot_faces, out);
                self.draw_tape(out);
                self.draw_about_legend(out);
                return;
            }
            _ => return,
        };
        shift_down(&mut out[start..], dy);
        if let Some(row) = row {
            let y = LINK_LEGEND_Y + self.canvas().extra() + dy;
            self.draw_menu_legends(row, y, out);
        }
    }

    fn draw_close_footer(&self, out: &mut Vec<Draw>) {
        let Phase::Ejecting { cart, .. } = &self.phase else {
            return;
        };
        if !self.footer_on_carousel_canvas() {
            return;
        }
        let start = out.len();
        // The framed power-off paints black and the picture, and never the slot. The other
        // close already draws the seated cart through the chrome.
        if self.framed_panel() && self.screen > 0.0 {
            self.draw_seated_mouth(cart, out);
        }
        self.draw_tape(out);
        draw_footer(
            self.canvas(),
            self.gauge(),
            self.bolt,
            self.shelf_clock,
            &self.net_icons(),
            footer_ink(self.light()),
            out,
        );
        shift_down(&mut out[start..], self.menu_footer_offset());
    }

    fn draw_seated_mouth(&self, stem: &str, out: &mut Vec<Draw>) {
        let Some((cart, face, size)) = self.shelf().find(stem) else {
            return;
        };
        let (rest, scale) = self.shelf().selected_at(self.canvas());
        SlotChrome {
            cart,
            face,
            size,
            rest,
            scale,
            seat: 1.0,
            turn: 0.0,
            spun: None,
            alert: None,
            dim: 0.0,
            screen: 0.0,
            game: false,
            over: true,
            behind: self.shelf().behind(stem),
            slot: self.slot_faces,
            canvas: self.canvas(),
        }
        .draw(out);
    }

    fn draw_about_legend(&self, out: &mut Vec<Draw>) {
        let Some(faces) = &self.quick_menu_faces else {
            return;
        };
        let [back, _, _, _, restart, _, _] = match self.light() {
            true => faces.legend_light,
            false => faces.legend,
        };
        let y = LINK_LEGEND_Y + self.canvas().extra();
        self.draw_side_legend(back, false, y, out);
        self.draw_side_legend(restart, true, y, out);
    }

    fn draw_menu_legends(&self, row: QuickRow, y: f32, out: &mut Vec<Draw>) {
        let Some(faces) = &self.quick_menu_faces else {
            return;
        };
        let [back, change, open, resume, _, hide, show] = match self.light() {
            true => faces.legend_light,
            false => faces.legend,
        };
        let left = match row.page() == QuickRow::PLAY {
            true => resume,
            false => back,
        };
        self.draw_side_legend(left, false, y, out);
        if let QuickRow::ScreenOf(platform) = row {
            let toggle = match self.state.is_shelf_hidden(platform) {
                true => show,
                false => hide,
            };
            if row.opens() {
                // Keep both actions on the right wing so the cartridge bay in the middle stays clear.
                let open_seen = open.1.saturating_sub(HINT_EDGE) as f32;
                let toggle_seen = toggle.1.saturating_sub(HINT_EDGE) as f32;
                let open_x = (self.canvas().w - LINK_LEGEND_EDGE - open_seen).round();
                let toggle_x = (open_x - toggle_seen - 4.0).round();
                out.push(Draw::Tex {
                    x: toggle_x,
                    y,
                    w: toggle.1 as f32,
                    h: MOUTH_H,
                    tex: toggle.0,
                    alpha: 1.0,
                });
                self.draw_side_legend(open, true, y, out);
            } else {
                self.draw_side_legend(toggle, true, y, out);
            }
            return;
        }
        let right = if row.opens() { open } else { change };
        self.draw_side_legend(right, true, y, out);
    }

    fn draw_side_legend(&self, face: (TexId, u32), right: bool, y: f32, out: &mut Vec<Draw>) {
        let seen = face.1.saturating_sub(HINT_EDGE) as f32;
        let x = if right {
            (self.canvas().w - LINK_LEGEND_EDGE - seen).round()
        } else {
            LINK_LEGEND_EDGE
        };
        out.push(Draw::Tex {
            x,
            y,
            w: face.1 as f32,
            h: MOUTH_H,
            tex: face.0,
            alpha: 1.0,
        });
    }

    fn chrome(&self, stem: &str, dim: f32, out: &mut Vec<Draw>) {
        let Some((cart, face, size)) = self.shelf().find(stem) else {
            return;
        };
        let alpha = self.alert_alpha();
        let (rest, scale) = self.shelf().selected_at(self.canvas());
        let at = Media::of(cart.platform).and_then(slot_ui::spin_at);
        let spun = match (&self.spin_faces, at) {
            (Some((built, disc, shell)), Some(at)) if built == stem => Some(Spun {
                disc: *disc,
                shell: *shell,
                at,
            }),
            _ => None,
        };
        SlotChrome {
            cart,
            face,
            size,
            rest,
            scale,
            seat: self.seat(),
            // A caddy whose disc has not been cut out of it stays still rather than spin whole.
            turn: match at.is_some() && spun.is_none() {
                true => 0.0,
                false => self.disc_turn(),
            },
            spun,
            alert: self.alert_face.filter(|_| alpha > 0.0).map(|t| (t, alpha)),
            dim,
            screen: self.screen,
            game: self.game_ready,
            over: !matches!(
                &self.phase,
                Phase::Inserting { resumed: true, .. }
                    | Phase::Playing { .. }
                    | Phase::Ejecting { .. }
                    | Phase::AppEjecting { .. }
            ),
            behind: self.shelf().behind(stem),
            slot: self.slot_faces,
            canvas: self.canvas(),
        }
        .draw(out);
    }

    pub fn alert_visible(&self) -> bool {
        self.alert_alpha() > 0.0
    }

    pub fn alert_alpha(&self) -> f32 {
        let (Some(from), Phase::Ejecting { t, .. }) = (self.refused_from, &self.phase) else {
            return 0.0;
        };
        let span = EJECT_S - from;
        if span <= 0.0 {
            return 0.0;
        }
        let u = ((t - from) / span).clamp(0.0, 1.0);
        ((ALERT_GONE - u) / (ALERT_GONE - ALERT_HOLD)).clamp(0.0, 1.0)
    }

    pub fn set_alert_face(&mut self, face: TexId) {
        self.alert_face = Some(face);
    }

    pub fn set_shutdown_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.shutdown_faces = faces;
    }

    /// The disc and cut-open shell `stem`'s face was split into, which turn and stay still as
    /// it spins up in the slot.
    pub fn set_spin_faces(&mut self, stem: String, disc: TexId, shell: TexId) {
        self.spin_faces = Some((stem, disc, shell));
    }

    pub fn set_link_menu_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.link_menu_faces = faces;
    }

    pub fn set_link_linked_face(&mut self, face: (TexId, u32, u32)) {
        self.link_linked_face = Some(face);
    }

    pub fn set_link_step_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.link_step_faces = faces;
    }

    pub fn set_link_fail_faces(&mut self, faces: Vec<(TexId, u32, u32)>) {
        self.link_fail_faces = faces;
    }

    pub fn set_link_legend_faces(&mut self, faces: Vec<(TexId, u32)>) {
        self.link_legend_faces = faces;
    }

    pub fn set_link_sprites(&mut self, sprites: LinkSprites) {
        self.link_sprites = Some(sprites);
    }

    pub fn set_link_shot(&mut self, tex: Option<TexId>) {
        self.link_shot = tex;
    }

    pub fn set_link_port(&mut self, tex: TexId) {
        if let Some(sprites) = &mut self.link_sprites {
            sprites.port.tex = tex;
        }
    }

    pub fn link_sprites_ready(&self) -> bool {
        self.link_sprites.is_some()
    }

    fn draw_game_menu(&self, menu: GameMenu, out: &mut Vec<Draw>) {
        if let Some(tex) = self.link_shot {
            out.push(Draw::Tex {
                x: 0.0,
                y: 0.0,
                w: OUT_W as f32,
                h: OUT_H as f32,
                tex,
                alpha: 1.0,
            });
        }
        out.push(Draw::Rect {
            x: 0.0,
            y: 0.0,
            w: OUT_W as f32,
            h: OUT_H as f32,
            colour: LINK_SCRIM,
        });
        if let Some(sprites) = &self.link_sprites {
            crate::link_screen::draw_link_art(menu, self.link_hardware, self.now(), sprites, out);
        }
        let line = match menu {
            GameMenu::Pick(role) => self.link_menu_faces.get(role.index()).copied(),
            GameMenu::Working { step, .. } => self
                .link_step_faces
                .get(step.shown(self.radio.warmed()).index())
                .copied(),
            GameMenu::Linked { .. } => self.link_linked_face,
            GameMenu::Failed { fail, .. } => fail
                .shown()
                .and_then(|i| self.link_fail_faces.get(i).copied()),
            GameMenu::Unplug { .. } => None,
        };
        if let Some((tex, w, h)) = line {
            out.push(Draw::Tex {
                x: ((OUT_W as f32 - w as f32) / 2.0).round(),
                y: LINK_TEXT_Y,
                w: w as f32,
                h: h as f32,
                tex,
                alpha: 1.0,
            });
        }
        let switchable = self.seated().is_some_and(|stem| self.link_switchable(stem));
        // Cancel and Mode stay on the left of the footer, Swap and Link on the right, so the
        // socket in the middle of the strip stays clear.
        let (left, right): (&[LinkLegend], &[LinkLegend]) = match menu {
            GameMenu::Pick(_) if switchable => (
                &[LinkLegend::Cancel, LinkLegend::Mode],
                &[LinkLegend::Swap, LinkLegend::Link],
            ),
            GameMenu::Pick(_) => (&[LinkLegend::Cancel], &[LinkLegend::Swap, LinkLegend::Link]),
            GameMenu::Working { .. } => (&[LinkLegend::Cancel], &[]),
            GameMenu::Linked { opened: true, .. } => (&[LinkLegend::Back], &[LinkLegend::EndLink]),
            GameMenu::Linked { .. } => (&[], &[]),
            GameMenu::Failed { .. } => (&[], &[LinkLegend::Ok]),
            GameMenu::Unplug { .. } => (&[], &[]),
        };
        self.draw_link_keys(left, false, out);
        self.draw_link_keys(right, true, out);
    }

    fn draw_link_keys(&self, keys: &[LinkLegend], right: bool, out: &mut Vec<Draw>) {
        let faces: Vec<(TexId, u32)> = keys
            .iter()
            .filter_map(|k| self.link_legend_faces.get(k.index()).copied())
            .collect();
        if faces.is_empty() {
            return;
        }
        let seen = |w: u32| w.saturating_sub(HINT_EDGE) as f32;
        let total = faces.iter().map(|(_, w)| seen(*w)).sum::<f32>()
            + LINK_LEGEND_GAP * faces.len().saturating_sub(1) as f32;
        let mut x = if right {
            (OUT_W as f32 - LINK_LEGEND_EDGE - total).round()
        } else {
            LINK_LEGEND_EDGE
        };
        for (tex, w) in faces {
            out.push(Draw::Tex {
                x,
                y: LINK_LEGEND_Y,
                w: w as f32,
                h: MOUTH_H,
                tex,
                alpha: 1.0,
            });
            x += seen(w) + LINK_LEGEND_GAP;
        }
    }

    fn auto_link(&self, stem: &str) -> Option<(&Cart, LinkKind)> {
        let cart = self.shelf().carts.iter().find(|c| c.stem == stem)?;
        let auto = link_kind(&cart.code, &cart.title, slot_store::header_clean(&cart.rom));
        Some((cart, auto))
    }

    fn on_shelf(&self) -> bool {
        matches!(self.phase, Phase::Shelf)
    }

    pub fn browsed_rom(&self) -> Option<&std::path::Path> {
        if !self.on_shelf() || !self.shelf_visible(self.shelf_at) {
            return None;
        }
        let shelf = self.shelf();
        shelf.carts.get(shelf.index).map(|c| c.rom.as_path())
    }

    fn insert(&mut self, clean: bool) {
        if !self.on_shelf() || !self.shelf_visible(self.shelf_at) {
            return;
        }
        let at = self.shelf().index;
        let Some((cart, platform)) = self.shelf_mut().carts.get_mut(at).map(|c| {
            c.read_header();
            (c.stem.clone(), c.platform)
        }) else {
            return;
        };
        if platform == Platform::Ports {
            return self.open_app(at);
        }
        if platform == Platform::Apps {
            self.play_held = None;
            self.phase = Phase::AppInserting { cart, t: 0.0 };
            return;
        }
        let native = self
            .root
            .as_deref()
            .is_some_and(|root| crate::pico8::runs_native(root, &self.shelf().carts[at]));
        if !native
            && platform == Platform::Pico8
            && crate::pico8::is_splore(&self.shelf().carts[at].rom)
        {
            eprintln!(
                "slot: launch: Splore needs PICO-8 in {}",
                slot_store::PICO8_DIR
            );
            self.hud.toast(Toast::NoBios, self.now());
            let title = slot_ui::label_text(&self.shelf().carts[at]);
            self.launch_error = Some((
                title,
                format!(
                    "Splore needs PICO-8 itself copied to {} on the SD card",
                    slot_store::PICO8_DIR
                ),
            ));
            return self.refuse();
        }
        if let Some(missing) = self.missing_bios(platform) {
            eprintln!("slot: launch: {cart} needs BIOS/{missing}, which is not on the card");
            self.hud.toast(Toast::NoBios, self.now());
            let title = slot_ui::label_text(&self.shelf().carts[at]);
            self.launch_error = Some((
                title,
                format!(
                    "{} games need the BIOS file BIOS/{missing} on the SD card",
                    platform.name()
                ),
            ));
            self.refuse();
            return;
        }
        eprintln!(
            "slot: launch: insert {cart} at {:.1} ms",
            crate::boot_time::ms()
        );
        self.play_held = None;
        self.refusal = None;
        self.refused_from = None;
        self.launch_error = None;
        if let Some(mark) = &self.loading {
            mark.set(&cart);
            self.marked = true;
            self.playing_since = None;
        }
        self.phase = Phase::Inserting {
            cart,
            t: 0.0,
            core_ready: false,
            resumed: false,
            clean,
        };
    }

    /// The first file a platform's core cannot start without that is not on the card.
    fn missing_bios(&self, platform: Platform) -> Option<&'static str> {
        let root = self.root.as_ref()?;
        crate::root::missing_bios(root, platform)
    }

    pub fn starting_clean(&self) -> bool {
        matches!(self.phase, Phase::Inserting { clean: true, .. })
    }

    fn hide_hold(&mut self) {
        let Some(at) = self.hide_held else {
            return;
        };
        if !self.on_shelf() || self.kiosk.active {
            self.hide_held = None;
        } else if self.now().saturating_sub(at) >= HIDE_HOLD_MS {
            self.hide_held = None;
            self.toggle_hidden();
        }
    }

    fn play_hold(&mut self) {
        let Some(at) = self.play_held else {
            return;
        };
        if !self.on_shelf() {
            self.play_held = None;
            return;
        }
        if self.now().saturating_sub(at) >= PLAY_HOLD_MS {
            self.insert(true);
        }
    }

    /// Puts away the game's menu and the pages that stand in place of it.
    fn close_game_overlays(&mut self) {
        self.in_game_menu = None;
        self.game_cast = None;
        self.cheats_page = None;
        self.save_backups = None;
        self.controls = None;
        self.shader_params = None;
        self.core_options = None;
    }

    fn eject(&mut self) {
        self.eject_overlay = match self.layout() {
            Layout::Framed => self.overlay_slide(),
            Layout::Native => 0.0,
        };
        self.close_game_overlays();
        let cart = match &mut self.phase {
            Phase::Playing { cart } | Phase::Inserting { cart, .. } => std::mem::take(cart),
            _ => return,
        };
        self.end_link();
        self.close_game_menu();
        self.finish_play_session();
        self.flush_eject(&cart);
        self.romm_sync_due = true;
        self.pending = None;
        self.refusal = None;
        self.refused_from = None;
        self.phase = Phase::Ejecting {
            cart,
            t: -EJECT_HOLD_S,
        };
    }

    fn flush_eject(&mut self, stem: &str) {
        self.settle_saves();
        let (Some(root), Some(snapshot)) = (&self.root, &self.snapshot) else {
            return;
        };
        let Some(state) = snapshot.state() else {
            eprintln!("slot: eject: the core gave up no state");
            return;
        };
        let (state, sav) = trusted_write(snapshot.as_ref(), state, "eject");
        let state = state.filter(|_| self.state.eject_save);
        // The card write runs beside the eject, which a disc's tens of MB held up otherwise.
        let (root, platform, core, stem) =
            (root.clone(), self.platform, self.core, stem.to_owned());
        let failing = self.card_writes.clone();
        let write = move || {
            let written = persist::eject(
                &root,
                platform,
                core,
                &stem,
                state.as_deref(),
                sav.as_deref(),
            );
            if let Err(e) = &written {
                eprintln!("slot: eject: {e}");
            }
            failing.wrote("eject", &written);
        };
        match std::thread::Builder::new()
            .name("slot-eject-save".into())
            .spawn(write)
        {
            Ok(h) => self.pending_save = Some(h),
            Err(e) => eprintln!("slot: eject: no writer thread: {e}"),
        }
        self.state.cart = None;
        self.state.cart_platform = None;
    }

    fn doze(&mut self) {
        if self.link_active() {
            self.end_link();
        }
        self.close_game_menu();
        self.letters = None;
        self.letters_hold = None;
        if matches!(self.phase, Phase::Doze { .. }) {
            return;
        }
        self.save_clock();
        self.state_writer.flush();
        self.finish_play_session();
        self.flush_resume();
        let cart = match &mut self.phase {
            Phase::Playing { cart } | Phase::Polaroids { cart } => Some(std::mem::take(cart)),
            _ => None,
        };
        if std::mem::take(&mut self.states_from_menu) {
            self.in_game_menu = Some(QuickRow::States);
        }
        self.polaroids = None;
        self.phase = Phase::Doze { cart };
        self.dozed_at = self.now();
        self.art_asleep = false;
        self.cool_radio();
        if let Some(power) = &mut self.power {
            power.on_close();
        }
    }

    fn wake(&mut self) {
        self.idle.input(self.now());
        let Phase::Doze { cart } = &mut self.phase else {
            return;
        };
        let woke_cart = cart.take();
        self.phase = match woke_cart.clone() {
            Some(cart) => Phase::Playing { cart },
            None => Phase::Shelf,
        };
        if let Some(cart) = woke_cart {
            self.start_play_session(&cart);
        }
        if let Some(power) = &mut self.power {
            power.on_open();
        }
    }

    pub fn on_doze_timeout(&mut self) {
        if !matches!(self.phase, Phase::Doze { .. }) || self.state.power_off_after == 0 {
            return;
        }
        self.begin_power_off();
    }

    /// Whether the device can enter hardware S3 suspend right now (not scraping art or linking).
    pub fn can_deep_sleep(&self) -> bool {
        matches!(self.phase, Phase::Doze { .. })
            && !self.shutting_down()
            && !self.link_active()
            && !self.finding_art_asleep()
    }

    /// How long to stay in S3 before an RTC wakealarm triggers auto power-off, or `None` for Never.
    pub fn suspend_timeout(&self) -> Option<std::time::Duration> {
        if self.state.power_off_after == 0 {
            None
        } else {
            Some(std::time::Duration::from_secs(
                u64::from(self.state.power_off_after) * 60,
            ))
        }
    }

    /// Enters hardware S3 Suspend-to-RAM through the platform, returning `(reason, elapsed_secs)`.
    pub fn suspend_to_ram(
        &mut self,
        timeout: Option<std::time::Duration>,
    ) -> (slot_power::WakeReason, u64) {
        match &mut self.power {
            Some(power) => power.suspend(timeout),
            None => (slot_power::WakeReason::Unsupported, 0),
        }
    }

    /// Wakes cleanly after S3 returned from a power-button press, suppressing any buffered wake
    /// press/tap for a short grace window so it cannot immediately send the device back to sleep.
    pub fn wake_from_suspend(&mut self) {
        self.suppress_power_until = self.now().saturating_add(600);
        self.woke_on_press = false;
        self.wake();
    }

    /// Persists resume state, saves, shelf position and playtime after an RTC wakealarm fires in
    /// S3, keeping the backlight off so the screen never flashes before powering off.
    pub fn prepare_suspend_poweroff(&mut self) {
        if let Some(power) = &mut self.power {
            power.on_close();
        }
        self.finish_play_session();
        self.remember_shelf();
        self.flush_resume();
        self.settle_saves();
        self.set_led(LedState::Off);
    }

    fn power_press(&mut self) {
        if std::mem::take(&mut self.woke_on_press) {
            return;
        }
        match self.phase {
            Phase::Doze { .. } => self.wake(),
            _ => self.doze(),
        }
    }

    fn hold_power(&mut self) {
        self.flush_resume();
        self.begin_power_off();
    }

    fn begin_restart(&mut self) {
        if self.shutting_down() {
            return;
        }
        self.finish_play_session();
        self.remember_shelf();
        self.shutdown = Some((PowerChoice::Restart, self.now() + SHUTDOWN_SHOW_MS));
        self.set_led(LedState::Off);
    }

    pub fn begin_reload(&mut self) {
        if self.shutting_down() {
            return;
        }
        self.finish_play_session();
        self.remember_shelf();
        self.shutdown = Some((PowerChoice::Reload, self.now() + SHUTDOWN_SHOW_MS));
        self.set_led(LedState::Off);
    }

    /// The full list of every core the highlighted game's system has, downloaded or not.
    fn open_core_list(&mut self) {
        let Some(root) = self.root.clone() else {
            return;
        };
        let Some(cart) = self.shelf().carts.get(self.shelf().index) else {
            return;
        };
        let cores = slot_store::all_cores_for_platform(&root, cart.platform);
        if cores.len() < 2 {
            return;
        }
        let chosen = slot_store::core_choice_for_platform(&root, &cart.stem, cart.platform);
        self.phase = Phase::Cores {
            cursor: cores.iter().position(|c| *c == chosen).unwrap_or(0),
        };
        self.shelf_mut().release_hold();
        self.play_held = None;
    }

    /// The Info page of the game on the shelf.
    fn open_info(&mut self) {
        if self.shelf().carts.get(self.shelf().index).is_none() {
            return;
        }
        self.phase = Phase::Info { page: 0 };
        self.shelf_mut().release_hold();
        self.play_held = None;
    }

    /// The game on the shelf's Info, one page of it, and how many pages there are.
    fn info_page(&self, page: usize) -> Option<(TextPage, usize)> {
        let cart = self.shelf().carts.get(self.shelf().index)?;
        let info = self
            .root
            .as_deref()
            .and_then(|root| crate::info::read(root, cart.platform, &cart.stem));
        let played = self.playtime.game_secs(cart.platform, &cart.stem);
        Some(crate::info::page(cart, info.as_ref(), played, page))
    }

    fn info_input(&mut self, page: usize, action: Action) {
        let Some((_, pages)) = self.info_page(page) else {
            self.phase = Phase::Shelf;
            return;
        };
        let page = page.min(pages - 1);
        self.phase = match action {
            Action::GbaDown(Btn::Left | Btn::Up | Btn::L1) => Phase::Info {
                page: page.saturating_sub(1),
            },
            Action::GbaDown(Btn::Right | Btn::Down | Btn::R1) => Phase::Info {
                page: (page + 1).min(pages - 1),
            },
            Action::GbaDown(Btn::B | Btn::A) | Action::QuickMenu => Phase::Shelf,
            _ => return,
        };
    }

    /// Whether `choice` can be opened: it came with unslot, was downloaded, or is a custom core.
    fn choice_on_card(&self, choice: &slot_store::CoreChoice) -> bool {
        match choice {
            slot_store::CoreChoice::Builtin(c) => self
                .root
                .as_deref()
                .map_or(!c.download_only(), |root| c.installed(root)),
            slot_store::CoreChoice::Custom(c) => {
                self.root.as_deref().is_some_and(|root| c.installed(root))
            }
        }
    }

    /// The game on the shelf and all built-in + installed custom cores its system has.
    fn shelf_cores(&self) -> Option<(&Cart, Vec<slot_store::CoreChoice>)> {
        let cart = self.shelf().carts.get(self.shelf().index)?;
        let cores = match self.root.as_deref() {
            Some(root) => slot_store::all_cores_for_platform(root, cart.platform),
            None => cart
                .platform
                .spec()
                .cores
                .iter()
                .copied()
                .map(slot_store::CoreChoice::Builtin)
                .collect(),
        };
        Some((cart, cores))
    }

    fn cores_input(&mut self, cursor: usize, action: Action) {
        let Some((_, cores)) = self.shelf_cores() else {
            self.phase = Phase::Shelf;
            return;
        };
        let n = cores.len();
        let cursor = cursor.min(n - 1);
        let picked = cores[cursor].clone();
        self.phase = match action {
            Action::GbaDown(Btn::Up) => Phase::Cores {
                cursor: (cursor + n - 1) % n,
            },
            Action::GbaDown(Btn::Down) => Phase::Cores {
                cursor: (cursor + 1) % n,
            },
            // The owner's PICO-8 is theirs to copy to the card; there is nothing to download.
            Action::GbaDown(Btn::A | Btn::Y)
                if picked.builtin().is_some_and(Core::runs_outside)
                    && !self.choice_on_card(&picked) =>
            {
                self.hud.toast(Toast::NoBios, self.now());
                self.refuse();
                Phase::Cores { cursor }
            }
            Action::GbaDown(Btn::A) if !self.choice_on_card(&picked) => {
                if let Some(core) = picked.builtin() {
                    self.with_cores(|c| c.download(core));
                }
                Phase::Cores { cursor }
            }
            Action::GbaDown(Btn::Y) if !self.choice_on_card(&picked) => return,
            Action::GbaDown(Btn::A) => {
                self.write_core_id(picked.id(), false);
                Phase::Shelf
            }
            Action::GbaDown(Btn::Y) => {
                self.write_core_id(picked.id(), true);
                Phase::Shelf
            }
            Action::GbaDown(Btn::B | Btn::Start) | Action::QuickMenu => Phase::Shelf,
            _ => return,
        };
    }

    /// Looks up the BIOS files again and opens their page.
    fn open_bios(&mut self, cursor: usize) {
        if let Some(root) = self.root.clone() {
            self.bios_report = crate::bios::report(&root, &self.art_platforms());
        }
        self.phase = Phase::Bios { cursor };
    }

    fn bios_input(&mut self, cursor: usize, action: Action) {
        let n = self.bios_report.len().max(1);
        let cursor = cursor.min(n - 1);
        self.phase = match action {
            Action::GbaDown(Btn::Up) => Phase::Bios {
                cursor: (cursor + n - 1) % n,
            },
            Action::GbaDown(Btn::Down) => Phase::Bios {
                cursor: (cursor + 1) % n,
            },
            Action::GbaDown(Btn::B) | Action::QuickMenu => Phase::QuickMenu {
                row: QuickRow::Bios,
            },
            _ => return,
        };
    }

    fn bios_page(&self, cursor: usize) -> ListPage {
        use crate::bios::State;
        let rows: Vec<ListRow> = self
            .bios_report
            .iter()
            .map(|e| ListRow {
                label: match e.others {
                    0 => format!("{}: {}", e.platform.short_name(), e.name),
                    n => format!("{}: {} +{n}", e.platform.short_name(), e.name),
                },
                detail: match (e.state, e.required) {
                    (State::Present, _) => "Present",
                    (State::Wrong, _) => "Wrong file",
                    (State::Missing, true) => "Missing",
                    (State::Missing, false) => "Optional",
                }
                .into(),
                bars: None,
                icon: None,
            })
            .collect();
        let short = self
            .bios_report
            .iter()
            .filter(|e| e.required && e.state != State::Present)
            .count();
        let status = match () {
            _ if rows.is_empty() => "No system on the card uses BIOS files".to_string(),
            _ if short == 0 => "Every BIOS file the games need is there".to_string(),
            _ => format!(
                "{short} required BIOS file{} short",
                if short == 1 { "" } else { "s" }
            ),
        };
        ListPage {
            title: "BIOS".into(),
            status,
            cursor: cursor.min(rows.len().saturating_sub(1)),
            rows,
            legends: vec![back_legend()],
        }
    }

    fn cores_page(&self, cursor: usize) -> Option<ListPage> {
        let (cart, cores) = self.shelf_cores()?;
        let (chosen, system) = self.root.as_deref().map_or_else(
            || (cores[0].clone(), cores[0].clone()),
            |root| {
                (
                    slot_store::core_choice_for_platform(root, &cart.stem, cart.platform),
                    slot_store::core_choice_for_system(root, cart.platform),
                )
            },
        );
        let cursor = cursor.min(cores.len() - 1);
        let rows = cores
            .iter()
            .map(|c| ListRow {
                label: c.name().into(),
                detail: match () {
                    _ if *c == chosen => "In use".into(),
                    _ if *c == system => "Default".into(),
                    _ if c.builtin().is_some_and(Core::runs_outside) && !self.choice_on_card(c) => {
                        "Not on card".into()
                    }
                    _ if !self.choice_on_card(c) => c
                        .builtin()
                        .and_then(|b| core_state(&self.cores_view, b))
                        .unwrap_or_else(|| "Download".into()),
                    _ if c.custom().is_some() => "Custom".into(),
                    _ => String::new(),
                },
                bars: None,
                icon: None,
            })
            .collect();
        let core = &cores[cursor];
        if core.builtin().is_some_and(Core::runs_outside) && !self.choice_on_card(core) {
            return Some(ListPage {
                title: "Core".into(),
                status: slot_ui::label_text(cart),
                cursor,
                rows,
                legends: with_action(None),
            });
        }
        if !self.choice_on_card(core) {
            let pending = core.builtin().is_some_and(|b| self.cores_view.pending(b));
            return Some(ListPage {
                title: "Core".into(),
                status: slot_ui::label_text(cart),
                cursor,
                rows,
                legends: with_action((!pending).then_some("Download")),
            });
        }
        let mut legends = with_action((*core != chosen).then_some("This Game"));
        if *core != system {
            let all = format!("All {}", cart.platform.short_name());
            legends.push(Legend::new(ButtonLegend::Y, &all));
        }
        Some(ListPage {
            title: "Core".into(),
            status: slot_ui::label_text(cart),
            cursor,
            rows,
            legends,
        })
    }

    /// The keyboard, for a game's name: the last search's to start from.
    fn open_search(&mut self, again: bool) {
        let query = self.search.as_ref().map_or("", |s| s.query.as_str());
        self.phase = Phase::Keyboard {
            keys: Keyboard::new(
                KeyLayout::General,
                "Search",
                Some("Done with nothing typed picks a game"),
                query,
            ),
            typing: Typing::Search { again },
            cursor: 0,
        };
        self.shelf_mut().release_hold();
        self.play_held = None;
    }

    /// Looks for `query` on every visible system's shelf and shows what it found.
    fn search_for(&mut self, query: &str) {
        let carts: Vec<&Cart> = self
            .carts()
            .filter(|c| !self.state.is_shelf_hidden(c.platform))
            .collect();
        let names: Vec<String> = carts.iter().map(|c| slot_ui::label_text(c)).collect();
        let found = crate::search::matches(names.iter().map(String::as_str), query)
            .into_iter()
            .map(|i| (carts[i].platform, carts[i].stem.clone()))
            .collect();
        self.search = Some(Search {
            query: query.trim().to_string(),
            found,
        });
        self.phase = Phase::Search { cursor: 0 };
        self.make_search_icons(0);
    }

    fn found_cart(&self, (platform, stem): &(Platform, String)) -> Option<&Cart> {
        self.carts()
            .find(|c| c.platform == *platform && c.stem == *stem)
    }

    /// Makes the pictures for the rows in view around `cursor` that do not have one yet: the
    /// game's cart, card or disc with its label, as the shelf shows it, shrunk.
    fn make_search_icons(&mut self, cursor: usize) {
        let (Some(search), Some(root)) = (&self.search, &self.root) else {
            return;
        };
        let page = ListPage {
            rows: vec![ListRow::default(); search.found.len()],
            cursor,
            ..ListPage::default()
        };
        let first = page.first_shown();
        let wanted: Vec<(Platform, String)> = search
            .found
            .iter()
            .skip(first)
            .take(slot_ui::LIST_ROWS)
            .filter(|key| !self.search_icons.contains_key(*key))
            .cloned()
            .collect();
        let root = root.clone();
        for key in wanted {
            let Some(cart) = self.found_cart(&key) else {
                continue;
            };
            let face = crate::label_cache::face(&root, cart);
            self.search_icons.insert(key, ListIcon::of(&face));
        }
    }

    fn search_input(&mut self, cursor: usize, action: Action) {
        let n = self.search.as_ref().map_or(0, |s| s.found.len());
        let cursor = cursor.min(n.saturating_sub(1));
        let cursor = match action {
            Action::GbaDown(Btn::Up) if n > 0 => (cursor + n - 1) % n,
            Action::GbaDown(Btn::Down) if n > 0 => (cursor + 1) % n,
            Action::GbaDown(Btn::A) if n > 0 => {
                let key = self.search.as_ref().map(|s| s.found[cursor].clone());
                if let Some(key) = key {
                    self.go_to_game(&key);
                }
                return;
            }
            Action::GbaDown(Btn::Y) => return self.open_search(true),
            Action::GbaDown(Btn::X) => return self.random_game(),
            Action::GbaDown(Btn::B) | Action::QuickMenu => {
                self.phase = Phase::Shelf;
                return;
            }
            _ => return,
        };
        self.make_search_icons(cursor);
        self.phase = Phase::Search { cursor };
    }

    /// Turns to the game's own system's shelf with the game in the slot.
    fn go_to_game(&mut self, (platform, stem): &(Platform, String)) {
        let at = self
            .shelves
            .iter()
            .position(|(rack, _)| *rack == Rack::Of(*platform));
        let Some(at) = at else {
            return;
        };
        let Some(i) = self.shelves[at]
            .1
            .carts
            .iter()
            .position(|c| c.stem == *stem)
        else {
            return;
        };
        self.phase = Phase::Shelf;
        if at != self.shelf_at {
            self.shelf_mut().release_hold();
            self.shelf_at = at;
            self.shelf_platform = slot_ui::Printed::default();
            self.slot_letter = None;
            self.slot_name = SlotName::Waiting;
        }
        self.shelves[at].1.select(i);
        self.remember_shelf();
    }

    fn search_page(&self, cursor: usize) -> ListPage {
        let Some(search) = &self.search else {
            return ListPage::default();
        };
        let rows: Vec<ListRow> = search
            .found
            .iter()
            .filter_map(|key| {
                let cart = self.found_cart(key)?;
                Some(ListRow {
                    label: slot_ui::label_text(cart),
                    detail: cart.platform.short_name().into(),
                    bars: None,
                    icon: self.search_icons.get(key).cloned(),
                })
            })
            .collect();
        let status = match rows.len() {
            0 => format!("No games match \u{201c}{}\u{201d}", search.query),
            1 => format!("1 game matches \u{201c}{}\u{201d}", search.query),
            n if n == crate::search::MOST => {
                format!(
                    "The first {n} games matching \u{201c}{}\u{201d}",
                    search.query
                )
            }
            n => format!("{n} games match \u{201c}{}\u{201d}", search.query),
        };
        let mut legends = vec![
            back_legend(),
            Legend::new(ButtonLegend::Y, "New Search"),
            Legend::new(ButtonLegend::X, "Random Game"),
        ];
        if !rows.is_empty() {
            legends.push(Legend::new(ButtonLegend::A, "Go to Game"));
        }
        ListPage {
            title: "Search".into(),
            status,
            cursor: cursor.min(rows.len().saturating_sub(1)),
            rows,
            legends,
        }
    }

    fn open_game_menu(&mut self) {
        if self.game_menu.is_some() {
            return;
        }
        if self.link_active() {
            return self.refuse();
        }
        // The Game Boy family links inside one core, on the GBA through the cores' own link or
        // mGBA's pair of machines and on the Game Boy through mGBA's pair, which slot has no
        // path of its own for; every other system plays as two copies of one core stepped
        // together, which needs a second controller and a core that can be stepped that way.
        if self.platform != Platform::Gba {
            if !self.platform.netplay(self.core) {
                self.hud.toast(Toast::NoLink, self.now());
                return;
            }
            // There is no link cable to plug a Super Nintendo into, so the screen shows the
            // wireless way of it, which is the one with nothing to plug in.
            self.link_hardware = LinkKind::Wireless;
            self.warm_radio();
            self.game_menu = Some(GameMenu::Pick(self.last_role));
            return;
        }
        if self.core == Core::Mgba {
            let wireless = self
                .seated()
                .is_some_and(|stem| self.link_mode(stem).0 == LinkKind::Wireless);
            if wireless {
                self.hud.toast(Toast::NeedsGpsp, self.now());
                return;
            }
            self.link_hardware = LinkKind::Cable;
            self.warm_radio();
            self.game_menu = Some(GameMenu::Pick(self.last_role));
            return;
        }
        if !self.platform.spec().link {
            self.hud.toast(Toast::NoLink, self.now());
            return;
        }
        let carried = self
            .seated()
            .and_then(|stem| self.auto_link(stem))
            .is_some_and(|(cart, _)| link_carried(&cart.code, &cart.title));
        if !carried {
            self.hud.toast(Toast::NoLink, self.now());
            return;
        }
        if self.core != Core::Gpsp {
            self.hud.toast(Toast::NeedsGpsp, self.now());
            return;
        }
        let hardware = self
            .seated()
            .map_or(LinkKind::Cable, |stem| self.link_mode(stem).0);
        self.link_hardware = hardware;
        self.warm_radio();
        self.game_menu = Some(GameMenu::Pick(self.last_role));
    }

    fn game_menu_shortcut(&mut self) {
        let Some(client_id) = self.link_client_id() else {
            return self.open_game_menu();
        };
        let now = self.now();
        self.game_menu = Some(GameMenu::Linked {
            role: LinkRow::from_client_id(client_id),
            worked: now,
            since: now,
            opened: true,
        });
    }

    fn end_link_from_menu(&mut self) {
        let role = self
            .link_client_id()
            .map_or(self.last_role, LinkRow::from_client_id);
        self.end_link();
        self.hud.toast(Toast::LinkEnded, self.now());
        self.unplug(role);
    }

    fn unplug(&mut self, role: LinkRow) {
        self.game_menu = Some(GameMenu::Unplug {
            role,
            since: self.now(),
        });
    }

    pub fn set_radio_jobs(&mut self, jobs: Box<dyn RadioJobs>) {
        self.radio = jobs;
    }

    fn game_menu_input(&mut self, action: Action) {
        let Some(menu) = self.game_menu else {
            return;
        };
        match menu {
            GameMenu::Pick(role) => match action {
                Action::GbaDown(Btn::Left) | Action::GbaDown(Btn::Right) => {
                    self.last_role = role.other();
                    self.game_menu = Some(GameMenu::Pick(role.other()));
                }
                Action::GbaDown(Btn::Select) => self.switch_hardware(),
                Action::GbaDown(Btn::A) => self.pick_link(role),
                Action::GbaDown(Btn::B) | Action::GameMenu => self.close_game_menu(),
                _ => {}
            },
            GameMenu::Working { .. } => {
                if action == Action::GbaDown(Btn::B) {
                    if let Some(starting) = &mut self.starting {
                        starting.starter.cancel();
                    }
                    if let Some(reload) = &mut self.reload {
                        reload.job().cancelled = true;
                    }
                }
            }
            GameMenu::Linked { opened: true, .. } => match action {
                Action::GbaDown(Btn::A) => self.end_link_from_menu(),
                Action::GbaDown(Btn::B) | Action::GameMenu => self.close_game_menu(),
                _ => {}
            },
            GameMenu::Linked { .. } => {}
            GameMenu::Failed { .. } => {
                if matches!(
                    action,
                    Action::GbaDown(Btn::A) | Action::GbaDown(Btn::B) | Action::GameMenu
                ) {
                    self.close_game_menu();
                }
            }
            GameMenu::Unplug { .. } => {}
        }
    }

    pub fn start_link(&mut self, starter: LinkStarter, client_id: u16) {
        self.start_link_from(starter, client_id, self.now());
    }

    fn start_link_from(&mut self, starter: LinkStarter, client_id: u16, since: Millis) {
        if let Some(mut old) = self.starting.replace(LinkStarting { starter, client_id }) {
            old.starter.cancel();
        }
        self.game_menu = Some(GameMenu::Working {
            role: LinkRow::from_client_id(client_id),
            step: LinkStep::Radio,
            since,
        });
    }

    fn switch_hardware(&mut self) {
        let Some(stem) = self.seated().map(str::to_string) else {
            return;
        };
        if !self.link_switchable(&stem) {
            return self.refuse();
        }
        let other = self.link_hardware.other();
        self.link_hardware = other;
        self.link_choices.insert(stem, other);
    }

    fn link_switchable(&self, stem: &str) -> bool {
        // Only a Game Boy Advance has two ways to link: a cable, or a Wireless Adapter.
        self.platform == Platform::Gba
            && self.auto_link(stem).is_some_and(|(cart, auto)| {
                serial_option(self.link_hardware.other(), auto, &cart.code, &cart.title)
                    != serial_option(self.link_hardware, auto, &cart.code, &cart.title)
            })
    }

    fn pick_link(&mut self, role: LinkRow) {
        let Some(stem) = self.seated().map(str::to_string) else {
            return;
        };
        // A netplay session runs the core the game is already on and sets nothing on it, so
        // there is nothing to load again: it starts as it stands.
        if self.platform != Platform::Gba {
            return self.start_link(
                LinkStarter::spawn(role.role(), link_port()),
                role.client_id(),
            );
        }
        let loaded = self.link_loaded.unwrap_or("auto");
        if self.core == Core::Mgba {
            let player = role.client_id() as u8;
            if self.link_player == Some(player) {
                return self.start_link(
                    LinkStarter::spawn(role.role(), link_port()),
                    role.client_id(),
                );
            }
            if self.snapshot.as_ref().is_some_and(|s| !s.resume_trusted()) {
                return self.refuse();
            }
            self.link_player = Some(player);
            self.reload = Some(LinkReload::Asked(
                Reload {
                    stem,
                    role,
                    cancelled: false,
                    from: self.link_hardware,
                    from_serial: loaded,
                },
                loaded,
            ));
            self.game_menu = Some(GameMenu::Working {
                role,
                step: LinkStep::Radio,
                since: self.now(),
            });
            return;
        }
        let (_, serial) = self.link_mode(&stem);
        if serial == loaded {
            return self.start_link(
                LinkStarter::spawn(role.role(), link_port()),
                role.client_id(),
            );
        }
        if self.snapshot.as_ref().is_some_and(|s| !s.resume_trusted()) {
            return self.refuse();
        }
        self.reload = Some(LinkReload::Asked(
            Reload {
                stem,
                role,
                cancelled: false,
                from: self.link_hardware.other(),
                from_serial: loaded,
            },
            serial,
        ));
        self.game_menu = Some(GameMenu::Working {
            role,
            step: LinkStep::Radio,
            since: self.now(),
        });
    }

    fn refuse_seated(&mut self) {
        self.close_game_menu();
        self.pending = None;
        let caught = self.seat();
        let cart = match &mut self.phase {
            Phase::Playing { cart } => Some(std::mem::take(cart)),
            Phase::Doze { cart } => {
                *cart = None;
                None
            }
            _ => None,
        };
        if let Some(cart) = cart {
            self.refuse_out(cart, caught);
        }
    }

    fn close_game_menu(&mut self) {
        self.game_menu = None;
        if let Some(mut starting) = self.starting.take() {
            starting.starter.cancel();
        }
        if !self.link_active() {
            self.cool_radio();
        }
        match &mut self.reload {
            Some(LinkReload::Asked(..)) => self.reload = None,
            Some(reload) => reload.job().cancelled = true,
            None => {}
        }
    }

    fn working_role(&self, client_id: u16) -> (LinkRow, Millis) {
        match self.game_menu {
            Some(GameMenu::Working { role, since, .. }) => (role, since),
            _ => (LinkRow::from_client_id(client_id), self.now()),
        }
    }

    fn poll_link(&mut self) {
        let Some(mut starting) = self.starting.take() else {
            return;
        };
        match starting.starter.poll() {
            None => self.starting = Some(starting),
            Some(LinkProgress::At(step)) => {
                if let Some(GameMenu::Working { role, since, .. }) = self.game_menu {
                    self.game_menu = Some(GameMenu::Working { role, step, since });
                }
                self.starting = Some(starting);
            }
            Some(LinkProgress::Ready(link)) => {
                let (role, worked) = self.working_role(starting.client_id);
                self.game_menu = Some(GameMenu::Linked {
                    role,
                    worked,
                    since: self.now(),
                    opened: false,
                });
                self.begin_link(starting.client_id);
                self.link_transport = Some((starting.client_id, Box::new(link)));
            }
            Some(LinkProgress::Failed(LinkFail::Cancelled)) => {
                self.game_menu = None;
                self.cool_radio();
            }
            Some(LinkProgress::Failed(fail)) => {
                // The failure panel only offers OK, so the Wi-Fi need not wait for it.
                self.cool_radio();
                let (role, worked) = self.working_role(starting.client_id);
                self.game_menu = Some(GameMenu::Failed {
                    role,
                    fail,
                    worked,
                    since: self.now(),
                });
            }
        }
    }

    fn write_core_id(&self, core_id: &str, all: bool) {
        let (Some(root), Some(cart)) = (
            self.root.clone(),
            self.shelf().carts.get(self.shelf().index),
        ) else {
            return;
        };
        if all {
            if let Err(e) = slot_store::write_system_core_id(&root, cart.platform, core_id) {
                eprintln!("slot: core: could not write system_core.txt: {e}");
                return;
            }
        }
        if let Err(e) = slot_store::write_game_core_id(&root, &cart.stem, cart.platform, core_id) {
            eprintln!("slot: core: could not write selected_core.txt: {e}");
        }
    }

    fn start_github_core_install(&mut self, input: String) {
        let Some(root) = self.root.clone() else {
            self.custom_core_note = Some("No SD card mounted".into());
            return;
        };
        let fallback_platform = self
            .selected_cart()
            .map(|c| c.platform)
            .filter(|p| !matches!(p, Platform::Apps | Platform::Ports))
            .unwrap_or(Platform::Gba);
        self.custom_core_note = None;
        let (tx, rx) = std::sync::mpsc::channel();
        let _ = std::thread::Builder::new()
            .name("slot-custom-core".into())
            .spawn(move || {
                let res = crate::custom_cores::inspect_github(&input).and_then(|insp| {
                    let plats = if insp.core.inferred_platforms.is_empty() {
                        vec![fallback_platform]
                    } else {
                        insp.core.inferred_platforms.clone()
                    };
                    crate::custom_cores::install_custom_core(
                        &root,
                        &insp.core,
                        plats,
                        Some(insp.repo),
                        Some(insp.tag),
                    )
                });
                let _ = tx.send(res);
            });
        self.custom_core_rx = Some(rx);
    }

    fn poll_custom_core(&mut self) {
        let Some(rx) = &self.custom_core_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(installed)) => {
                self.custom_core_rx = None;
                let plats: String = installed
                    .platforms
                    .iter()
                    .map(|p| p.dir_name())
                    .collect::<Vec<_>>()
                    .join(", ");
                self.custom_core_note = Some(format!("Installed {} ({plats})", installed.name));
                self.buzz(35, 0);
            }
            Ok(Err(e)) => {
                self.custom_core_rx = None;
                self.custom_core_note = Some(e);
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.custom_core_rx = None;
                self.custom_core_note = Some("Core install stopped".into());
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    fn begin_power_off(&mut self) {
        if self.powering_off() {
            return;
        }
        if self.link_active() {
            self.end_link();
        }
        self.close_game_menu();
        self.finish_play_session();
        self.remember_shelf();
        self.shutdown = Some((PowerChoice::PowerOff, self.now() + SHUTDOWN_SHOW_MS));
        self.set_led(LedState::Off);
    }

    pub fn on_battery(&mut self, b: Battery) {
        if b.percent > BATTERY_CRITICAL || self.powering_off() {
            return;
        }
        if matches!(b.charge, Charge::Charging | Charge::Full) {
            return;
        }
        self.flush_resume();
        self.begin_power_off();
    }

    /// With Art While Asleep on, the first moment of a doze with the Wi-Fi up starts a search
    /// for every game's missing label.
    fn find_art_asleep(&mut self) {
        if !self.state.art_asleep
            || self.art_asleep
            || !matches!(self.phase, Phase::Doze { .. })
            || self.wifi_view.connected.is_none()
            || self.scrape_view.running
            || !self.battery_lasts()
        {
            return;
        }
        let Some(scraper) = &self.scraper else {
            return;
        };
        let missing = self.art_wanted(None);
        self.art_asleep = true;
        if !missing.is_empty() {
            scraper.fetch(missing);
            self.scrape_view = scraper.view();
        }
    }

    /// Whether the battery can spare a search while asleep: charging, or not yet low.
    fn battery_lasts(&self) -> bool {
        self.battery().is_none_or(|b| {
            matches!(b.charge, Charge::Charging | Charge::Full) || b.percent > BATTERY_LOW
        })
    }

    /// Whether a doze is kept from timing out by its search for art.
    fn finding_art_asleep(&self) -> bool {
        self.scrape_view.running && self.battery_lasts()
    }

    fn doze_expired(&self) -> bool {
        if self.link_active() || self.finding_art_asleep() {
            return false;
        }
        if !matches!(self.phase, Phase::Doze { .. }) || self.state.power_off_after == 0 {
            return false;
        }
        self.now().saturating_sub(self.dozed_at) >= self.state.power_off_after as Millis * 60_000
    }

    pub fn settle_saves(&mut self) {
        self.state_writer.flush();
        if let Some(h) = self.pending_save.take() {
            let _ = h.join();
        }
    }

    fn autosave(&mut self) {
        self.autosave_at = self.now() + AUTOSAVE_MS;
        // Taking a Dreamcast state holds the game up for a quarter second, and writing it can stall
        // the game's reads from the card for seconds. It is still written on sleep, eject, power
        // off and a flat battery.
        if self.platform == Platform::Dreamcast {
            return;
        }
        self.settle_saves();
        let (Some(root), Some(snapshot), Some(cart)) = (&self.root, &self.snapshot, self.seated())
        else {
            return;
        };
        let Some(state) = snapshot.state() else {
            eprintln!("slot: autosave: the core gave up no state");
            return;
        };
        let (state, sav) = trusted_write(snapshot.as_ref(), state, "autosave");
        let (root, platform, core, cart) =
            (root.clone(), self.platform, self.core, cart.to_owned());
        let failing = self.card_writes.clone();
        let write = move || {
            let written = persist::flush(
                &root,
                platform,
                core,
                &cart,
                state.as_deref(),
                sav.as_deref(),
            );
            if let Err(e) = &written {
                eprintln!("slot: autosave: {e}");
            }
            failing.wrote("autosave", &written);
        };
        match std::thread::Builder::new()
            .name("slot-autosave".into())
            .spawn(write)
        {
            Ok(h) => self.pending_save = Some(h),
            Err(e) => eprintln!("slot: autosave: no writer thread: {e}"),
        }
    }

    pub fn flush_resume(&mut self) {
        self.settle_saves();
        self.autosave_at = self.now() + AUTOSAVE_MS;
        let (Some(root), Some(snapshot), Some(cart)) = (&self.root, &self.snapshot, self.seated())
        else {
            return;
        };
        let Some(state) = snapshot.state() else {
            eprintln!("slot: flush: the core gave up no state");
            return;
        };
        let (state, sav) = trusted_write(snapshot.as_ref(), state, "flush");
        let written = persist::flush(
            root,
            self.platform,
            self.core,
            cart,
            state.as_deref(),
            sav.as_deref(),
        );
        if let Err(e) = &written {
            eprintln!("slot: flush: {e}");
        }
        self.card_writes.wrote("flush", &written);
    }

    fn ring(&self) -> Option<StateRing> {
        let (Some(root), Some(cart)) = (&self.root, self.seated()) else {
            return None;
        };
        Some(StateRing::new(root, self.platform, self.core, cart))
    }

    fn seated(&self) -> Option<&str> {
        match &self.phase {
            Phase::Playing { cart } | Phase::Polaroids { cart } => Some(cart),
            _ => None,
        }
    }

    fn entries(&self) -> Vec<StateEntry> {
        self.ring().and_then(|r| r.list().ok()).unwrap_or_default()
    }

    fn open_polaroids(&mut self) {
        if self.link_active() {
            return self.refuse();
        }
        let entries = self.entries();
        if entries.is_empty() {
            return self.refuse();
        }
        let Phase::Playing { cart } = &mut self.phase else {
            return;
        };
        let cart = std::mem::take(cart);
        let mut p = Polaroids::new(entries);
        p.set_undo(self.undo_label());
        p.set_loads(self.may_load_state());
        self.polaroids = Some(p);
        self.phase = Phase::Polaroids { cart };
        self.push_hint_faces();
    }

    fn close_polaroids(&mut self) {
        let Phase::Polaroids { cart } = &mut self.phase else {
            return;
        };
        let cart = std::mem::take(cart);
        self.polaroids = None;
        self.phase = Phase::Playing { cart };
        if std::mem::take(&mut self.states_from_menu) {
            self.in_game_menu = Some(QuickRow::States);
        }
    }

    fn load_selected(&mut self) {
        let state = self
            .polaroids
            .as_ref()
            .and_then(|p| p.selected())
            .map(|e| e.state.clone());
        let refused = state.map(|state| self.load_file(&state)) == Some(false);
        if !refused {
            self.states_from_menu = false;
            self.close_polaroids();
        }
    }

    fn delete_selected(&mut self) {
        let stamp = self
            .polaroids
            .as_ref()
            .and_then(|p| p.selected())
            .map(|e| e.stamp.clone());
        let (Some(stamp), Some(ring)) = (stamp, self.ring()) else {
            return;
        };
        if let Err(e) = ring.remove(&stamp) {
            eprintln!("slot: delete: {e}");
            return;
        }
        if self.undo_targets(&stamp) {
            self.pending = None;
        }
        let Some(p) = &mut self.polaroids else {
            return;
        };
        p.remove_selected();
        if p.is_empty() {
            self.close_polaroids();
        }
    }

    fn undo_targets(&self, stamp: &str) -> bool {
        match self.pending.as_ref() {
            Some((PendingUndo::Save { stamp: pending, .. }, _)) => pending == stamp,
            _ => false,
        }
    }

    fn load_newest(&mut self) {
        let Some(newest) = self.entries().first().map(|e| e.state.clone()) else {
            return self.refuse();
        };
        self.load_file(&newest);
    }

    fn load_file(&mut self, state: &Path) -> bool {
        if !self.may_load_state() {
            self.refuse();
            return false;
        }
        let Some(snapshot) = &self.snapshot else {
            return false;
        };
        let bytes = match slot_store::read_state(state) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("slot: load: {e}");
                return false;
            }
        };
        let prior = snapshot.state();
        snapshot.load(bytes);
        self.hud.toast(Toast::StateLoaded, self.now());
        if let Some(prior) = prior {
            self.pending = Some((PendingUndo::Load { prior }, self.now()));
        }
        true
    }

    fn save_state(&mut self) {
        let (Some(ring), Some(snapshot)) = (self.ring(), &self.snapshot) else {
            return;
        };
        if !snapshot.resume_trusted() {
            eprintln!("slot: save: the core refused the resume it was given, not pushing a state");
            return self.refuse();
        }
        let Some(state) = snapshot.state() else {
            eprintln!("slot: save: the core gave up no state");
            return;
        };
        let thumb = snapshot.thumb().unwrap_or_default();
        let stamp = free_stamp(&ring, self.wall_secs());
        let evicted = doomed(&ring);
        if let Err(e) = ring.push(&state, &thumb, &stamp) {
            eprintln!("slot: save: {e}");
            return;
        }
        self.hud.toast(Toast::StateSaved, self.now());
        self.romm_sync_due = true;
        self.pending = Some((PendingUndo::Save { stamp, evicted }, self.now()));
    }

    pub fn undo_available(&self, now: Millis) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|(_, at)| now.saturating_sub(*at) <= UNDO_GRACE_MS)
    }

    pub fn undo_label(&self) -> Option<&'static str> {
        if !self.undo_available(self.now()) {
            return None;
        }
        match self.pending.as_ref()?.0 {
            PendingUndo::Save { .. } => Some("undo save"),
            PendingUndo::Load { .. } => Some("undo load"),
        }
    }

    pub fn set_legend_faces(&mut self, faces: Vec<TexId>) {
        self.legend_faces = faces;
        self.push_hint_faces();
    }

    pub fn set_undo_face(&mut self, face: Option<TexId>) {
        self.undo_face = face;
        self.push_hint_faces();
    }

    fn push_hint_faces(&mut self) {
        let mut faces = self.legend_faces.clone();
        faces.extend(self.undo_face);
        if let Some(p) = &mut self.polaroids {
            p.set_hint_faces(faces);
        }
    }

    pub fn set_icon_faces(&mut self, faces: Vec<TexId>) {
        self.hud.set_icons(faces);
    }

    pub fn set_toast_faces(&mut self, faces: Vec<TexId>) {
        self.hud.set_toasts(faces);
    }

    pub fn toast(&self) -> Option<Toast> {
        self.hud.said(self.now())
    }

    pub fn card_alarm(&self) -> bool {
        self.hud.alarmed()
    }

    pub fn undo(&mut self, now: Millis) {
        if !self.undo_available(now) {
            self.pending = None;
            return;
        }
        if matches!(&self.pending, Some((PendingUndo::Load { .. }, _))) && !self.may_load_state() {
            return self.refuse();
        }
        let Some((what, _)) = self.pending.take() else {
            return;
        };
        match what {
            PendingUndo::Save { stamp, evicted } => self.undo_save(&stamp, evicted),
            PendingUndo::Load { prior } => {
                if let Some(snapshot) = &self.snapshot {
                    snapshot.load(prior);
                }
            }
        }
        self.close_polaroids();
    }

    fn undo_save(&self, stamp: &str, evicted: Option<(String, Vec<u8>, Vec<u8>)>) {
        let Some(ring) = self.ring() else {
            return;
        };
        if let Err(e) = ring.remove(stamp) {
            eprintln!("slot: undo: {e}");
            return;
        }
        let Some((stamp, state, thumb)) = evicted else {
            return;
        };
        if let Err(e) = ring.push(&state, &thumb, &stamp) {
            eprintln!("slot: undo: {e}");
        }
    }

    pub fn polaroid_entries(&self) -> &[StateEntry] {
        match &self.polaroids {
            Some(p) => &p.entries,
            None => &[],
        }
    }

    pub fn set_polaroid_faces(&mut self, faces: Vec<TexId>) {
        if let Some(p) = &mut self.polaroids {
            p.set_faces(faces);
        }
    }

    pub fn polaroid_stamp(&self) -> Option<&str> {
        self.polaroids
            .as_ref()
            .and_then(|p| p.selected())
            .map(|e| e.stamp.as_str())
    }

    pub fn polaroid_title(&self, now: &str) -> String {
        self.polaroids
            .as_ref()
            .map_or_else(String::new, |p| p.title(now))
    }

    pub fn set_polaroid_title_face(&mut self, face: TexId) {
        if let Some(p) = &mut self.polaroids {
            p.set_title_face(Some(face));
        }
    }
}

fn trusted_write(
    snapshot: &dyn Snapshot,
    state: Vec<u8>,
    verb: &str,
) -> (Option<Vec<u8>>, Option<Vec<u8>>) {
    let state = if snapshot.resume_trusted() {
        Some(state)
    } else {
        eprintln!(
            "slot: {verb}: the core refused the resume it was given, not overwriting the saved one"
        );
        None
    };
    let sav = snapshot.save_ram();
    let sav = if snapshot.save_ram_trusted() {
        sav
    } else {
        if sav.is_some() {
            eprintln!(
                "slot: {verb}: the core refused the save ram it was given, not overwriting the saved one"
            );
        }
        None
    };
    (state, sav)
}

fn up(level: u8, step: u8, max: u8) -> u8 {
    level.saturating_add(step).min(max)
}

/// B, which leaves every page for the one it was opened from.
/// The cores to download, a system's after the one before's, each once.
fn downloadable_cores() -> Vec<Core> {
    let mut cores = Vec::new();
    for p in Platform::ALL {
        for c in p.spec().cores {
            if c.download_only() && !cores.contains(c) {
                cores.push(*c);
            }
        }
    }
    cores
}

/// How a downloaded core stands, when it is on the card or on its way.
fn core_state(v: &CoresView, core: Core) -> Option<String> {
    match v.downloading {
        Some((c, pct)) if c == core => Some(format!("{pct}%")),
        _ if v.queued.contains(&core) => Some("Waiting".into()),
        _ if v.outdated(core) => Some("Update".into()),
        _ if v.installed(core) => Some("Downloaded".into()),
        _ => None,
    }
}

fn back_legend() -> Legend {
    Legend::new(ButtonLegend::B, "Back")
}

/// A game's size, as the RomM library lists it.
fn size_label(bytes: u64) -> String {
    match bytes {
        0 => String::new(),
        b if b < 1_000_000 => format!("{} KB", b.div_ceil(1000)),
        b => format!("{:.1} MB", b as f64 / 1e6),
    }
}

/// Back, and A for `action` when there is one.
fn with_action(action: Option<&str>) -> Vec<Legend> {
    let mut legends = vec![back_legend()];
    legends.extend(action.map(|a| Legend::new(ButtonLegend::A, a)));
    legends
}

fn shader_value(shader: Shader) -> QuickValue {
    match shader {
        Shader::Off => QuickValue::Off,
        Shader::Lcd3x => QuickValue::Lcd3x,
        Shader::Grid => QuickValue::Grid,
        Shader::Dot => QuickValue::Dot,
        Shader::Simpletex => QuickValue::Simpletex,
    }
}

pub fn runahead_for(core: Core, platform: Platform, frames: u8) -> u8 {
    match (core, platform) {
        (Core::Mgba, Platform::Gba) => frames,
        _ => 0,
    }
}

fn tint_alpha(tint: WallpaperTint) -> f32 {
    match tint {
        WallpaperTint::Off => 0.0,
        WallpaperTint::Low => 0.25,
        WallpaperTint::Medium => 0.45,
        WallpaperTint::High => 0.65,
    }
}

fn ff_next(from: u8, right: bool) -> u8 {
    let n = FF_SPEEDS.len();
    let at = FF_SPEEDS.iter().position(|&v| v == from).unwrap_or(0);
    FF_SPEEDS[if right {
        (at + 1) % n
    } else {
        (at + n - 1) % n
    }]
}

fn clock_screen(utc: i64, offset_min: i16, from_menu: bool) -> Phase {
    Phase::SetClock {
        picker: ClockPicker::local(utc, offset_min),
        seed: utc - utc.rem_euclid(60),
        from_menu,
    }
}

fn system_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn doomed(ring: &StateRing) -> Option<(String, Vec<u8>, Vec<u8>)> {
    let entries = ring.list().ok()?;
    let oldest = entries.get(RING_MAX - 1)?;
    let (state, thumb) = ring.read(&oldest.stamp).ok()?;
    Some((oldest.stamp.clone(), state, thumb))
}

fn free_stamp(ring: &StateRing, now: i64) -> String {
    let taken: Vec<String> = ring
        .list()
        .map(|l| l.into_iter().map(|e| e.stamp).collect())
        .unwrap_or_default();
    let newest = taken.iter().filter_map(|s| parse_stamp(s)).max();
    let mut secs = newest.map_or(now, |n| now.max(n + 1));
    let mut stamp = format_stamp(secs);
    while taken.contains(&stamp) {
        secs += 1;
        stamp = format_stamp(secs);
    }
    stamp
}

fn next_minutes(value: u8, choices: &[u8], right: bool) -> u8 {
    let at = choices.iter().position(|n| *n == value).unwrap_or(0);
    choices[(at + if right { 1 } else { choices.len() - 1 }) % choices.len()]
}

/// A line of the panel saying why a game would not start: its text, style, and the space it
/// takes down the panel.
type PanelLine = (String, crate::studio_view::Style, f32);

/// What the screen says when a netplay session is refused or given up.
fn refusal_toast(fail: Reject) -> Toast {
    match fail {
        Reject::Protocol => Toast::SlotMismatch,
        Reject::Core => Toast::CoreMismatch,
        Reject::Rom => Toast::GameMismatch,
        Reject::State => Toast::GameRefused,
        Reject::Drift => Toast::LinkDrifted,
    }
}

impl App {
    pub fn studio_open(&self) -> bool {
        self.studio.is_some()
    }

    pub fn studio(&self) -> Option<&crate::studio::Studio> {
        self.studio.as_ref()
    }

    pub fn studio_session(&self) -> u64 {
        self.studio_session
    }

    fn can_open_studio(&self) -> bool {
        if self.kiosk.active {
            return false;
        }
        self.selected_cart()
            .is_some_and(|c| !matches!(c.platform, Platform::Apps | Platform::Ports))
    }

    fn can_open_studio_browser(&self) -> bool {
        if self.kiosk.active {
            return false;
        }
        self.carts()
            .any(|c| !matches!(c.platform, Platform::Apps | Platform::Ports))
    }

    pub fn studio_browser(&self) -> Option<&crate::studio_browser::StudioBrowser> {
        self.studio_browser.as_ref()
    }

    pub fn open_studio_browser(&mut self) {
        if !self.can_open_studio_browser() {
            return;
        }
        let initial = self
            .selected_cart()
            .map(|c| c.platform)
            .filter(|p| !matches!(p, Platform::Apps | Platform::Ports));
        let carts: Vec<Cart> = self.carts().cloned().collect();
        self.phase = Phase::Shelf;
        let mut browser = crate::studio_browser::StudioBrowser::new(carts, initial);
        let m = crate::studio_browser::BrowserMetrics::for_canvas(self.canvas().w, self.canvas().h);
        browser.keep_visible(m);
        self.studio_browser = Some(browser);
    }

    fn studio_browser_input(&mut self, action: Action) {
        let m = crate::studio_browser::BrowserMetrics::for_canvas(self.canvas().w, self.canvas().h);
        let effect = match action {
            Action::QuickMenu | Action::Eject => Some(crate::studio_browser::BrowserEffect::Close),
            Action::GbaDown(btn) => self.studio_browser.as_mut().and_then(|b| b.press(btn, m)),
            _ => None,
        };
        match effect {
            Some(crate::studio_browser::BrowserEffect::Close) => {
                self.studio_browser = None;
                self.phase = Phase::QuickMenu {
                    row: QuickRow::CartStudio,
                };
            }
            Some(crate::studio_browser::BrowserEffect::Edit(cart)) => {
                self.open_studio_for(cart);
            }
            None => {}
        }
    }

    pub fn open_studio(&mut self) {
        let Some(cart) = self.selected_cart().cloned() else {
            return;
        };
        self.open_studio_for(cart);
    }

    pub fn open_studio_for(&mut self, cart: Cart) {
        if matches!(cart.platform, Platform::Apps | Platform::Ports) || self.kiosk.active {
            return;
        }
        let has_render = slot_ui::raw_render_of(&cart).is_some();
        let tag = cart.label.as_deref().and_then(slot_ui::label_tag);
        let wifi = self.wifi_view.ip.is_some();
        let mut s = crate::studio::Studio::new(cart.clone(), wifi, has_render, tag);
        self.studio_art = crate::scrape::StudioArt::default();
        self.studio_fetch_rx = None;
        self.studio_session = self.studio_session.wrapping_add(1);
        self.studio_gen = self.studio_gen.wrapping_add(1);
        self.studio_face = None;
        self.studio_under = None;
        self.studio_chips = None;
        if wifi {
            if let Some(root) = self.root.clone() {
                s.fetching = true;
                let (tx, rx) = std::sync::mpsc::channel();
                let _ = std::thread::Builder::new()
                    .name("slot-studio-art".into())
                    .spawn(move || {
                        let _ = tx.send(crate::scrape::studio_fetch(&root, &cart));
                    });
                self.studio_fetch_rx = Some(rx);
            }
        }
        self.studio = Some(s);
    }

    fn poll_studio_fetch(&mut self) {
        let Some(rx) = &self.studio_fetch_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok(art)) => {
                self.studio_fetch_rx = None;
                let has_render = art.render.is_some();
                let has_real = art.real.is_some();
                let has_logo = art.logo.is_some();
                let has_box = art.box_label.is_some();
                let problems = art.problems.clone();
                for p in &problems {
                    eprintln!("slot: studio: {p}");
                }
                self.studio_art = art;
                let mut alarm = false;
                if let Some(s) = &mut self.studio {
                    s.art_arrived(has_render, has_real, has_logo, has_box, problems);
                    self.studio_gen = self.studio_gen.wrapping_add(1);
                    alarm = s.art_alert().is_some_and(|(error, _, _)| error);
                }
                if alarm {
                    self.cue(Sfx::Error);
                    self.buzz(BUZZ_REFUSE_MS, 0);
                }
            }
            Ok(Err(why)) => {
                self.studio_fetch_rx = None;
                eprintln!("slot: studio: art fetch failed: {why}");
                if let Some(s) = &mut self.studio {
                    s.art_error(why);
                    self.studio_gen = self.studio_gen.wrapping_add(1);
                }
                self.cue(Sfx::Error);
                self.buzz(BUZZ_REFUSE_MS, 0);
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.studio_fetch_rx = None;
                if let Some(s) = &mut self.studio {
                    s.art_error("The art download stopped unexpectedly".to_string());
                    self.studio_gen = self.studio_gen.wrapping_add(1);
                }
                self.cue(Sfx::Error);
                self.buzz(BUZZ_REFUSE_MS, 0);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
        }
    }

    fn studio_input(&mut self, action: Action) {
        let effect = match action {
            Action::QuickMenu | Action::Eject => Some(crate::studio::Effect::Close),
            Action::GbaDown(btn) => {
                let before = self.studio.as_ref().map(|s| (s.shell, s.ground, s.wearing));
                let eff = self.studio.as_mut().and_then(|s| s.press(btn));
                let after = self.studio.as_ref().map(|s| (s.shell, s.ground, s.wearing));
                if before != after {
                    self.studio_gen = self.studio_gen.wrapping_add(1);
                }
                eff
            }
            _ => None,
        };
        match effect {
            Some(crate::studio::Effect::Close) => self.close_studio(),
            Some(crate::studio::Effect::Fetch) if self.studio_fetch_rx.is_none() => {
                if let (Some(root), Some(s)) = (self.root.clone(), &self.studio) {
                    let cart = s.cart.clone();
                    let (tx, rx) = std::sync::mpsc::channel();
                    let _ = std::thread::Builder::new()
                        .name("slot-studio-art".into())
                        .spawn(move || {
                            let _ = tx.send(crate::scrape::studio_fetch(&root, &cart));
                        });
                    self.studio_fetch_rx = Some(rx);
                }
            }
            Some(crate::studio::Effect::Fetch) | None => {}
        }
    }

    fn close_studio(&mut self) {
        let Some(studio) = self.studio.take() else {
            return;
        };
        self.studio_fetch_rx = None;
        let art = std::mem::take(&mut self.studio_art);
        let Some(root) = self.root.clone() else {
            return;
        };
        let platform = studio.cart.platform;
        let stem = studio.cart.stem.clone();
        let label_dir = root.join("Labels").join(platform.dir_name());
        let label_path = label_dir.join(format!("{stem}.png"));
        let mut changed_art = false;

        // 1. Persist newly fetched ScreenScraper cutout render if we got one.
        if let Some(render) = art.render.as_deref() {
            let renders_dir = label_dir.join(slot_ui::RENDERS);
            let render_path = renders_dir.join(format!("{stem}.png"));
            if !render_path.exists()
                && std::fs::create_dir_all(&renders_dir).is_ok()
                && slot_store::atomic_write(&render_path, render).is_ok()
            {
                // Ensure a label file also exists so `render_of()` can locate `Renders/<stem>.png`.
                if !label_path.exists() {
                    if let Some(png) = art
                        .real
                        .as_deref()
                        .or(art.logo_label.as_deref())
                        .or(art.box_label.as_deref())
                    {
                        let _ = slot_store::atomic_write(&label_path, png);
                    } else if let Some(png) =
                        slot_ui::text_label_png(&studio.shaped(), studio.current_ground())
                    {
                        let _ = slot_store::atomic_write(&label_path, &png);
                    }
                }
                changed_art = true;
            }
        }

        // 2. Persist shell override (None restores ScreenScraper render / automatic shell).
        let shell_changed = studio.shell != studio.cart.shell;
        if shell_changed {
            if let Err(e) =
                slot_store::cart_shell::write_choice(&root, &stem, studio.shell.as_ref())
            {
                eprintln!("slot: studio: could not save cart shell: {e}");
            }
        }

        // 3. Persist label image if changed or recolored.
        let mut new_label: Option<PathBuf> = None;
        if studio.label_changed || studio.recolored() {
            let (lw, lh) = slot_ui::label_size(&studio.shaped());
            let png = match studio.wearing {
                crate::studio::LabelKind::Real => art.real,
                crate::studio::LabelKind::Logo => art
                    .logo
                    .as_deref()
                    .and_then(|l| {
                        slot_ui::scraped_label_with_ground(
                            l,
                            studio.current_ground(),
                            lw * 2,
                            lh * 2,
                        )
                    })
                    .or(art.logo_label),
                crate::studio::LabelKind::BoxArt => art.box_label,
                crate::studio::LabelKind::Text => {
                    slot_ui::text_label_png(&studio.shaped(), studio.current_ground())
                }
                crate::studio::LabelKind::Existing => {
                    if let Some(logo) = art.logo.as_deref().filter(|_| studio.recolored()) {
                        slot_ui::scraped_label_with_ground(
                            logo,
                            studio.current_ground(),
                            lw * 2,
                            lh * 2,
                        )
                    } else if studio.recolored() {
                        slot_ui::text_label_png(&studio.shaped(), studio.current_ground())
                    } else {
                        None
                    }
                }
            };
            if let Some(bytes) = png {
                if std::fs::create_dir_all(&label_dir).is_ok()
                    && slot_store::atomic_write(&label_path, &bytes).is_ok()
                {
                    new_label = Some(label_path.clone());
                    changed_art = true;
                }
            }
        } else if changed_art && label_path.is_file() {
            new_label = Some(label_path.clone());
        }

        // 4. Invalidate cached RGBA & refresh every shelf copy of this cart immediately.
        if shell_changed || changed_art {
            let _ = std::fs::remove_file(crate::label_cache::cache_path(&root, &studio.cart));
            let render_cache = root
                .join(crate::label_cache::DIR)
                .join(platform.dir_name())
                .join(slot_ui::RENDERS)
                .join(format!("{stem}.rgba"));
            let _ = std::fs::remove_file(render_cache);
            for (at, (_, shelf)) in self.shelves.iter_mut().enumerate() {
                for i in 0..shelf.carts.len() {
                    let c = &shelf.carts[i];
                    if c.platform != platform || c.stem != stem {
                        continue;
                    }
                    if shell_changed {
                        shelf.set_shell(i, studio.shell);
                    }
                    if let Some(path) = &new_label {
                        shelf.relabel(i, path.clone());
                    }
                    if shelf.face(i).is_some() {
                        self.relabelled.push((at, i));
                    }
                }
            }
            if let Some(browser) = &mut self.studio_browser {
                let mut updated = studio.cart.clone();
                if shell_changed {
                    updated.shell = studio.shell;
                }
                if let Some(path) = new_label {
                    updated.label = Some(path);
                }
                browser.update_cart(&updated);
            }
            let key = (platform, stem);
            self.browser_faces.remove(&key);
            self.browser_invalidated.push(key);
        }
    }

    pub fn studio_preview_job(&self) -> Option<crate::studio_faces::PreviewJob> {
        let s = self.studio.as_ref()?;
        Some(crate::studio_faces::PreviewJob {
            gen: self.studio_gen,
            cart: s.shaped(),
            using_render: s.using_render(),
            wearing: s.wearing,
            ground: s.current_ground(),
            art: self.studio_art.clone(),
            existing_render: slot_ui::raw_render_of(&s.cart),
        })
    }

    pub fn studio_view(&self) -> Option<crate::studio_view::View> {
        let s = self.studio.as_ref()?;
        Some(crate::studio_view::view(self.canvas().w, s))
    }

    pub fn set_studio_face(
        &mut self,
        face: (TexId, u32, u32),
        under: Option<[(TexId, u32, u32); 2]>,
    ) {
        self.studio_face = Some(face);
        self.studio_under = under;
    }

    pub fn set_studio_chips(&mut self, tex: TexId, w: u32, h: u32, cell: u32) {
        self.studio_chips = Some((tex, w, h, cell));
    }

    pub fn has_studio_text(&self, text: &str, style: crate::studio_view::Style) -> bool {
        self.studio_texts.contains_key(&(text.to_string(), style))
    }

    pub fn set_studio_text(
        &mut self,
        text: String,
        style: crate::studio_view::Style,
        face: (TexId, u32, u32),
    ) {
        self.studio_texts.insert((text, style), face);
    }

    pub fn has_studio_legend(&self, legend: crate::studio::Legend) -> bool {
        self.studio_legends.contains_key(&legend)
    }

    pub fn set_studio_legend(&mut self, legend: crate::studio::Legend, face: (TexId, u32, u32)) {
        self.studio_legends.insert(legend, face);
    }

    pub fn browser_view(&self) -> Option<crate::studio_browser::BrowserView> {
        let b = self.studio_browser.as_ref()?;
        let c = self.canvas();
        Some(crate::studio_browser::browser_view(c.w, c.h, b))
    }

    pub fn browser_wanted_carts(&self) -> Vec<Cart> {
        let Some(b) = self.studio_browser.as_ref() else {
            return Vec::new();
        };
        let c = self.canvas();
        let m = crate::studio_browser::BrowserMetrics::for_canvas(c.w, c.h);
        b.wanted_carts(m)
    }

    pub fn browser_faces_map(&self) -> &HashMap<(Platform, String), (TexId, u32, u32, u64)> {
        &self.browser_faces
    }

    pub fn take_browser_invalidated(&mut self) -> Vec<(Platform, String)> {
        std::mem::take(&mut self.browser_invalidated)
    }

    pub fn touch_browser_tick(&mut self) -> u64 {
        self.browser_tick = self.browser_tick.wrapping_add(1);
        self.browser_tick
    }

    pub fn evict_oldest_browser_face(
        &mut self,
        keep: &std::collections::HashSet<(Platform, String)>,
        max: usize,
    ) -> Option<TexId> {
        if self.browser_faces.len() < max {
            return None;
        }
        let victim = self
            .browser_faces
            .iter()
            .filter(|(k, _)| !keep.contains(*k))
            .min_by_key(|(_, (_, _, _, t))| *t)
            .map(|(k, _)| k.clone())?;
        self.browser_faces.remove(&victim).map(|(tex, _, _, _)| tex)
    }

    pub fn set_browser_face(&mut self, key: (Platform, String), tex: TexId, w: u32, h: u32) {
        let tick = self.touch_browser_tick();
        self.browser_faces.insert(key, (tex, w, h, tick));
    }

    pub fn has_browser_text(&mut self, text: &str, style: crate::studio_view::Style) -> bool {
        let tick = self.touch_browser_tick();
        if let Some(entry) = self.browser_texts.get_mut(&(text.to_string(), style)) {
            entry.3 = tick;
            return true;
        }
        false
    }

    pub fn evict_oldest_browser_text(&mut self, max: usize) -> Option<TexId> {
        if self.browser_texts.len() < max {
            return None;
        }
        let victim = self
            .browser_texts
            .iter()
            .min_by_key(|(_, (_, _, _, t))| *t)
            .map(|(k, _)| k.clone())?;
        self.browser_texts.remove(&victim).map(|(tex, _, _, _)| tex)
    }

    pub fn set_browser_text(
        &mut self,
        text: String,
        style: crate::studio_view::Style,
        tex: TexId,
        w: u32,
        h: u32,
    ) {
        let tick = self.touch_browser_tick();
        self.browser_texts.insert((text, style), (tex, w, h, tick));
    }

    pub fn has_browser_legend(&self, legend: crate::studio_browser::BrowserLegend) -> bool {
        self.browser_legends.contains_key(&legend)
    }

    pub fn set_browser_legend(
        &mut self,
        legend: crate::studio_browser::BrowserLegend,
        face: (TexId, u32, u32),
    ) {
        self.browser_legends.insert(legend, face);
    }

    fn draw_cutting_mat(&self, out: &mut Vec<Draw>) {
        let canvas = self.canvas();
        out.push(Draw::Rect {
            x: 0.0,
            y: 0.0,
            w: canvas.w,
            h: canvas.h,
            colour: [0.122, 0.267, 0.216, 1.0],
        });
        let step = 24.0;
        let mut x = step;
        let mut idx = 1u32;
        while x < canvas.w {
            let major = idx.is_multiple_of(5);
            out.push(Draw::Rect {
                x,
                y: 0.0,
                w: 1.0,
                h: canvas.h,
                colour: [0.76, 0.91, 0.85, if major { 0.14 } else { 0.055 }],
            });
            x += step;
            idx += 1;
        }
        let mut y = step;
        let mut idy = 1u32;
        while y < canvas.h {
            let major = idy.is_multiple_of(5);
            out.push(Draw::Rect {
                x: 0.0,
                y,
                w: canvas.w,
                h: 1.0,
                colour: [0.76, 0.91, 0.85, if major { 0.14 } else { 0.055 }],
            });
            y += step;
            idy += 1;
        }
    }

    fn draw_studio_browser(&self, out: &mut Vec<Draw>) {
        use crate::studio_browser::{browser_view, BrowserItem, BrowserMetrics};
        use crate::studio_view::Align;
        let Some(browser) = &self.studio_browser else {
            return;
        };
        let canvas = self.canvas();
        self.draw_cutting_mat(out);

        let v = browser_view(canvas.w, canvas.h, browser);
        for item in &v.items {
            match item {
                BrowserItem::Rect { x, y, w, h, color } => {
                    out.push(Draw::Rect {
                        x: *x,
                        y: *y,
                        w: *w,
                        h: *h,
                        colour: *color,
                    });
                }
                BrowserItem::Cart {
                    key,
                    x,
                    y,
                    w,
                    h,
                    alpha,
                    turn,
                } => {
                    if let Some(&(tex, fw, fh, _)) = self.browser_faces.get(key) {
                        let scale = (*w / fw.max(1) as f32).min(*h / fh.max(1) as f32);
                        let dw = (fw as f32 * scale).round();
                        let dh = (fh as f32 * scale).round();
                        let dx = (*x + (*w - dw) / 2.0).round();
                        let dy = (*y + (*h - dh) / 2.0).round();
                        if turn.abs() > 0.001 {
                            out.push(Draw::Turned {
                                x: dx,
                                y: dy,
                                w: dw,
                                h: dh,
                                tex,
                                alpha: *alpha,
                                turn: *turn,
                            });
                        } else {
                            out.push(Draw::Tex {
                                x: dx,
                                y: dy,
                                w: dw,
                                h: dh,
                                tex,
                                alpha: *alpha,
                            });
                        }
                    } else {
                        out.push(Draw::Rect {
                            x: *x + *w * 0.12,
                            y: *y + *h * 0.12,
                            w: *w * 0.76,
                            h: *h * 0.76,
                            colour: [1.0, 1.0, 1.0, 0.07 * *alpha],
                        });
                    }
                }
                BrowserItem::Text {
                    text,
                    style,
                    align,
                    x,
                    y,
                    alpha,
                } => {
                    if let Some(&(tex, tw, th, _)) = self.browser_texts.get(&(text.clone(), *style))
                    {
                        let w = tw as f32;
                        let h = th as f32;
                        let dx = match align {
                            Align::Left => *x,
                            Align::Center => *x - w / 2.0,
                            Align::Right => *x - w,
                        };
                        out.push(Draw::Tex {
                            x: dx.round(),
                            y: y.round(),
                            w,
                            h,
                            tex,
                            alpha: *alpha,
                        });
                    }
                }
            }
        }

        // Bottom legend strip inside the footer bar.
        let m = BrowserMetrics::for_canvas(canvas.w, canvas.h);
        let legends = browser.legends();
        let faces: Vec<(TexId, u32, u32)> = legends
            .iter()
            .filter_map(|l| self.browser_legends.get(l).copied())
            .collect();
        if !faces.is_empty() {
            let gap = 18.0;
            let total_w: f32 = faces.iter().map(|(_, w, _)| *w as f32).sum::<f32>()
                + gap * faces.len().saturating_sub(1) as f32;
            let mut lx = ((canvas.w - total_w) / 2.0).round();
            let max_h = faces.iter().map(|(_, _, h)| *h).max().unwrap_or(24) as f32;
            let ly = (canvas.h - m.footer_h + (m.footer_h - max_h) / 2.0).round();
            for (tex, w, h) in faces {
                out.push(Draw::Tex {
                    x: lx,
                    y: ly,
                    w: w as f32,
                    h: h as f32,
                    tex,
                    alpha: 0.92,
                });
                lx += w as f32 + gap;
            }
        }
    }

    fn draw_studio(&self, out: &mut Vec<Draw>) {
        use crate::studio_view::{layout, view, Align, Item, CART_TILT, CHIP_SIZE};
        let Some(studio) = &self.studio else {
            return;
        };
        let canvas = self.canvas();
        self.draw_cutting_mat(out);

        // Flat header & footer bars matching the Cart Studio Browser.
        let header_h = if canvas.h >= 600.0 { 56.0 } else { 0.0 };
        let footer_h = 52.0;
        let bar = [0.05, 0.13, 0.10, 0.55];
        let rule = [0.76, 0.91, 0.85, 0.18];
        if header_h > 0.0 {
            out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w: canvas.w,
                h: header_h,
                colour: bar,
            });
            out.push(Draw::Rect {
                x: 0.0,
                y: header_h,
                w: canvas.w,
                h: 1.0,
                colour: rule,
            });
            let title = crate::studio_browser::ellipsize(&slot_ui::label_text(&studio.cart), 34);
            if let Some(&(tex, tw, th)) = self
                .studio_texts
                .get(&(title, crate::studio_view::Style::Heading))
            {
                out.push(Draw::Tex {
                    x: 28.0,
                    y: 14.0,
                    w: tw as f32,
                    h: th as f32,
                    tex,
                    alpha: 0.96,
                });
            }
        }
        out.push(Draw::Rect {
            x: 0.0,
            y: canvas.h - footer_h,
            w: canvas.w,
            h: footer_h,
            colour: bar,
        });
        out.push(Draw::Rect {
            x: 0.0,
            y: canvas.h - footer_h,
            w: canvas.w,
            h: 1.0,
            colour: rule,
        });

        let lay = layout(canvas.w, studio);
        let y_off = ((canvas.h - footer_h - header_h - 422.0) / 2.0 + header_h)
            .max(header_h)
            .floor();
        let tilt = CART_TILT.to_radians();
        let v = view(canvas.w, studio);

        for item in &v.items {
            match item {
                Item::Cart => {
                    if let Some([(int_tex, _, _), (back_tex, _, _)]) = self.studio_under {
                        out.push(Draw::Turned {
                            x: lay.cart_x,
                            y: lay.cart_y + y_off,
                            w: lay.cart_w,
                            h: lay.cart_h,
                            tex: back_tex,
                            alpha: 1.0,
                            turn: tilt,
                        });
                        out.push(Draw::Turned {
                            x: lay.cart_x,
                            y: lay.cart_y + y_off,
                            w: lay.cart_w,
                            h: lay.cart_h,
                            tex: int_tex,
                            alpha: 1.0,
                            turn: tilt,
                        });
                    }
                    if let Some((tex, _, _)) = self.studio_face {
                        out.push(Draw::Turned {
                            x: lay.cart_x,
                            y: lay.cart_y + y_off,
                            w: lay.cart_w,
                            h: lay.cart_h,
                            tex,
                            alpha: 1.0,
                            turn: tilt,
                        });
                    }
                }
                Item::Rect { x, y, w, h, color } => {
                    out.push(Draw::Rect {
                        x: *x,
                        y: *y + y_off,
                        w: *w,
                        h: *h,
                        colour: *color,
                    });
                }
                Item::Dot { x, y, size, alpha } => {
                    out.push(Draw::Rect {
                        x: *x,
                        y: *y + y_off,
                        w: *size,
                        h: *size,
                        colour: [1.0, 1.0, 1.0, *alpha],
                    });
                }
                Item::Chip {
                    cell,
                    row,
                    x,
                    y,
                    selected,
                } => {
                    let cy = *y + y_off;
                    if *selected {
                        let pad = 2.0;
                        let bx = *x - pad;
                        let by = cy - pad;
                        let bw = CHIP_SIZE + pad * 2.0;
                        let bh = CHIP_SIZE + pad * 2.0;
                        let b = 2.0;
                        out.push(Draw::Rect {
                            x: bx,
                            y: by,
                            w: bw,
                            h: bh,
                            colour: [1.0, 1.0, 1.0, 0.16],
                        });
                        for (rx, ry, rw, rh) in [
                            (bx, by, bw, b),
                            (bx, by + bh - b, bw, b),
                            (bx, by + b, b, bh - 2.0 * b),
                            (bx + bw - b, by + b, b, bh - 2.0 * b),
                        ] {
                            out.push(Draw::Rect {
                                x: rx,
                                y: ry,
                                w: rw,
                                h: rh,
                                colour: [1.0, 1.0, 1.0, 0.92],
                            });
                        }
                    }
                    if let Some((tex, aw, ah, csize)) = self.studio_chips {
                        let uw = csize as f32 / aw as f32;
                        let vh = csize as f32 / ah as f32;
                        let u0 = (*cell * csize) as f32 / aw as f32;
                        let v0 = (*row * csize) as f32 / ah as f32;
                        out.push(Draw::Part {
                            x: *x,
                            y: cy,
                            w: CHIP_SIZE,
                            h: CHIP_SIZE,
                            tex,
                            alpha: 1.0,
                            uv: [u0, v0, uw, vh],
                        });
                    }
                }
                Item::Text {
                    text,
                    style,
                    align,
                    x,
                    y,
                    alpha,
                    scale,
                } => {
                    if let Some(&(tex, tw, th)) = self.studio_texts.get(&(text.clone(), *style)) {
                        let w = tw as f32 * *scale;
                        let h = th as f32 * *scale;
                        let dx = match align {
                            Align::Left => *x,
                            Align::Center => *x - w / 2.0,
                            Align::Right => *x - w,
                        };
                        out.push(Draw::Tex {
                            x: dx.round(),
                            y: (*y + y_off).round(),
                            w,
                            h,
                            tex,
                            alpha: *alpha,
                        });
                    }
                }
            }
        }

        // Bottom legend strip.
        let legends = studio.legends();
        let faces: Vec<(TexId, u32, u32)> = legends
            .iter()
            .filter_map(|l| self.studio_legends.get(l).copied())
            .collect();
        if !faces.is_empty() {
            let gap = 20.0;
            let total_w: f32 = faces.iter().map(|(_, w, _)| *w as f32).sum::<f32>()
                + gap * faces.len().saturating_sub(1) as f32;
            let mut lx = ((canvas.w - total_w) / 2.0).round();
            let max_h = faces.iter().map(|(_, _, h)| *h).max().unwrap_or(24) as f32;
            let ly = (canvas.h - footer_h + (footer_h - max_h) / 2.0).round();
            for (tex, w, h) in faces {
                out.push(Draw::Tex {
                    x: lx,
                    y: ly,
                    w: w as f32,
                    h: h as f32,
                    tex,
                    alpha: 0.9,
                });
                lx += w as f32 + gap;
            }
        }
    }
}

/// Smoothed, rate-limited per-LED directional wave controller for 8-LED stick rings.
///
/// Each stick independently illuminates a directional wave along its 8 LEDs pointing in the
/// exact direction the stick is pushed (using measured hardware ring angles: Left ring LED 0
/// at top counter-clockwise, Right ring LED 0 at right counter-clockwise), with a subtle
/// travelling surge while held and a calm glide back to the resting `StickLedColor` on release.
/// Updates are capped at <= 12.5 Hz (80 ms) with a channel deadband so serial is never spammed.
#[derive(Clone, Debug, Default)]
struct ReactiveLed {
    left: [[f32; 3]; 8],
    right: [[f32; 3]; 8],
    left_dir: Option<[f32; 2]>,
    right_dir: Option<[f32; 2]>,
    left_hold_until: Millis,
    right_hold_until: Millis,
    last_sent: Option<(slot_power::StickLedRing, slot_power::StickLedRing)>,
    last_send_ms: Millis,
}

const REACTIVE_DEADZONE: f32 = 0.28;
const REACTIVE_HOLD_MS: Millis = 550;
const REACTIVE_INTERVAL_MS: Millis = 80;
const REACTIVE_DEADBAND: i16 = 10;
const REACTIVE_SMOOTH: f32 = 0.28;

/// Physical LED 0 angle (in degrees, +x = 0°, +y = 90°) on Anbernic H700 rings (both CCW):
/// Left ring: 0=Top (-90°), 2=Left (180°), 4=Bottom (90°), 6=Right (0°).
/// Right ring: 0=Right (0°), 2=Top (-90°), 4=Left (180°), 6=Bottom (90°).
const LEFT_RING_START_DEG: f32 = -90.0;
const RIGHT_RING_START_DEG: f32 = 0.0;

fn dim_rgb([r, g, b]: [u8; 3], factor: f32) -> [u8; 3] {
    [
        (f32::from(r) * factor).round().clamp(0.0, 255.0) as u8,
        (f32::from(g) * factor).round().clamp(0.0, 255.0) as u8,
        (f32::from(b) * factor).round().clamp(0.0, 255.0) as u8,
    ]
}

fn hsv_to_rgb(h_deg: f32, s: f32, v: f32) -> [f32; 3] {
    let h = h_deg.rem_euclid(360.0) / 60.0;
    let c = v * s;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [(r + m) * 255.0, (g + m) * 255.0, (b + m) * 255.0]
}

#[allow(clippy::too_many_arguments)]
fn update_ring(
    x: i16,
    y: i16,
    start_deg: f32,
    rest: [f32; 3],
    now: Millis,
    cur: &mut [[f32; 3]; 8],
    dir: &mut Option<[f32; 2]>,
    hold_until: &mut Millis,
) -> ([[u8; 3]; 8], [u8; 3]) {
    let fx = f32::from(x) / 32767.0;
    let fy = f32::from(y) / 32767.0;
    let mag = fx.hypot(fy);
    let active = if mag >= REACTIVE_DEADZONE {
        let d = [fx / mag, fy / mag];
        *dir = Some(d);
        *hold_until = now.saturating_add(REACTIVE_HOLD_MS);
        Some((d, true))
    } else if now < *hold_until {
        dir.map(|d| (d, false))
    } else {
        *dir = None;
        None
    };

    // Subtle travelling wave phase while actively pushing (1.4s period: chill, not frantic).
    let phase = ((now % 1400) as f32 / 1400.0) * 2.0 - 1.0;
    let mut out = [[0u8; 3]; 8];
    let mut peak = [
        rest[0].round().clamp(0.0, 255.0) as u8,
        rest[1].round().clamp(0.0, 255.0) as u8,
        rest[2].round().clamp(0.0, 255.0) as u8,
    ];

    if let Some(([dx, dy], pushing)) = active {
        let hue = dy.atan2(dx).to_degrees().rem_euclid(360.0);
        let accent = hsv_to_rgb(hue, 0.92, 1.0);
        peak = [
            accent[0].round().clamp(0.0, 255.0) as u8,
            accent[1].round().clamp(0.0, 255.0) as u8,
            accent[2].round().clamp(0.0, 255.0) as u8,
        ];
        for i in 0..8 {
            let rad = (start_deg - 45.0 * i as f32).to_radians();
            let align = rad.cos() * dx + rad.sin() * dy;
            let spot = ((align + 0.25) / 1.25).clamp(0.0, 1.0).powf(1.8);
            let wave = if pushing {
                let dist = (align - phase).abs();
                (1.0 - dist * 1.4).clamp(0.0, 1.0) * 0.35
            } else {
                0.0
            };
            let w = (spot + wave).clamp(0.0, 1.0);
            let bg = 0.22;
            let target = [
                rest[0] * bg * (1.0 - w) + accent[0] * w,
                rest[1] * bg * (1.0 - w) + accent[1] * w,
                rest[2] * bg * (1.0 - w) + accent[2] * w,
            ];
            for c in 0..3 {
                cur[i][c] += (target[c] - cur[i][c]) * REACTIVE_SMOOTH;
                out[i][c] = cur[i][c].round().clamp(0.0, 255.0) as u8;
            }
        }
    } else {
        for i in 0..8 {
            for c in 0..3 {
                cur[i][c] += (rest[c] - cur[i][c]) * REACTIVE_SMOOTH;
                out[i][c] = cur[i][c].round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    (out, peak)
}

fn ring_changed(a: &[[u8; 3]; 8], b: &[[u8; 3]; 8]) -> bool {
    (0..8).any(|i| {
        (0..3).any(|c| (i16::from(a[i][c]) - i16::from(b[i][c])).abs() >= REACTIVE_DEADBAND)
    })
}

impl ReactiveLed {
    fn reset(&mut self, rest: [u8; 3]) {
        let f = [f32::from(rest[0]), f32::from(rest[1]), f32::from(rest[2])];
        self.left = [f; 8];
        self.right = [f; 8];
        self.left_dir = None;
        self.right_dir = None;
        self.left_hold_until = 0;
        self.right_hold_until = 0;
        self.last_sent = Some(([rest; 8], [rest; 8]));
        self.last_send_ms = 0;
    }

    #[allow(clippy::type_complexity)]
    fn step(
        &mut self,
        sticks: [i16; 4],
        rest: [u8; 3],
        now: Millis,
    ) -> Option<([[u8; 3]; 8], [[u8; 3]; 8], [u8; 3], [u8; 3])> {
        let rest_f = [f32::from(rest[0]), f32::from(rest[1]), f32::from(rest[2])];
        if self.last_sent.is_none() {
            self.reset(rest);
        }
        let (left, peak_l) = update_ring(
            sticks[0],
            sticks[1],
            LEFT_RING_START_DEG,
            rest_f,
            now,
            &mut self.left,
            &mut self.left_dir,
            &mut self.left_hold_until,
        );
        let (right, peak_r) = update_ring(
            sticks[2],
            sticks[3],
            RIGHT_RING_START_DEG,
            rest_f,
            now,
            &mut self.right,
            &mut self.right_dir,
            &mut self.right_hold_until,
        );

        if now.saturating_sub(self.last_send_ms) < REACTIVE_INTERVAL_MS {
            return None;
        }
        let changed = match &self.last_sent {
            Some((prev_l, prev_r)) => ring_changed(&left, prev_l) || ring_changed(&right, prev_r),
            None => true,
        };
        if !changed {
            return None;
        }
        self.last_send_ms = now;
        self.last_sent = Some((left, right));
        Some((left, right, peak_l, peak_r))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_cart(platform: Platform, stem: &str) -> Cart {
        Cart {
            platform,
            stem: stem.to_string(),
            rom: PathBuf::from(format!("Games/{}/{stem}.iso", platform.dir_name())),
            label: None,
            title: String::new(),
            code: String::new(),
            shell: None,
        }
    }

    #[test]
    fn peer_back_clears_transient_loss_and_preserves_the_session() {
        let mut app = App::new(vec![test_cart(Platform::Gba, "Emerald")]);
        app.phase = Phase::Playing {
            cart: "Emerald".into(),
        };
        app.begin_link(0);
        assert_eq!(app.link_badge(), LinkBadge::Hosting);

        app.peer_lost();
        assert_eq!(app.link_badge(), LinkBadge::HostingLost);
        for _ in 0..60 {
            app.update(1.0 / 60.0);
        }
        assert!(app.link_active());
        assert_eq!(app.link_badge(), LinkBadge::HostingLost);

        // Peer recovers before LINK_LOST_MS expires: countdown clears and badge heals.
        app.peer_back();
        assert_eq!(app.link_badge(), LinkBadge::Hosting);
        for _ in 0..180 {
            app.update(1.0 / 60.0);
        }
        assert!(
            app.link_active(),
            "a recovered session was still torn down after LINK_LOST_MS"
        );
        assert_eq!(app.link_badge(), LinkBadge::Hosting);
    }
    #[test]
    fn reactive_stick_led_respects_deadzone_rate_limit_and_independent_rings() {
        let rest = [100, 120, 150];
        let mut r = ReactiveLed::default();
        r.reset(rest);

        // Small jitter inside deadzone never emits a frame.
        assert_eq!(r.step([2000, -1500, 1000, 500], rest, 200), None);

        // Deflect left stick RIGHT (+x): LED 6 is Right on the left ring, LED 2 is Left (opposite).
        let mut emitted = None;
        let mut last_emit_ms = 0;
        for step in 1..=6 {
            let now = 200 + step * 80;
            if let Some(frame) = r.step([30_000, 0, 0, 0], rest, now) {
                emitted = Some(frame);
                last_emit_ms = now;
            }
        }
        let (left, right, _, _) = emitted.expect("expected reactive update on left stick");
        assert!(
            left[6][0] > left[2][0] + 80,
            "left ring LED 6 (Right) should lead LED 2 (Left): {left:?}"
        );
        assert_eq!(right, [rest; 8], "right ring should stay at resting color");

        // Rate limit: 16ms after last emission must not emit.
        assert_eq!(
            r.step([30_000, 0, 0, -30_000], rest, last_emit_ms + 16),
            None
        );

        // Deflect right stick UP (-y): LED 2 is Top on the right ring, LED 6 is Bottom (opposite).
        let mut right_emitted = None;
        for step in 1..=6 {
            let now = last_emit_ms + step * 80;
            if let Some(frame) = r.step([30_000, 0, 0, -30_000], rest, now) {
                right_emitted = Some(frame);
            }
        }
        let (_, right_after, _, _) =
            right_emitted.expect("expected reactive update on right stick");
        let sum = |c: [u8; 3]| u16::from(c[0]) + u16::from(c[1]) + u16::from(c[2]);
        assert!(
            sum(right_after[2]) > sum(right_after[6]) + 80,
            "right ring LED 2 (Top) should lead LED 6 (Bottom): {right_after:?}"
        );
    }
}
