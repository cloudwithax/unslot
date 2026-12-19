use crate::bitmaps::{button_legend, ButtonLegend};
use crate::draw::{Canvas, Draw, TexId, OUT_H, OUT_W};
use crate::plate::{
    blit, centred_hints, word_face, word_ink, UndoFace, CAP_GAP, HINT_EDGE, HINT_H, LEGEND_GAP,
};
use crate::power_menu::{MENU_H, MENU_INK, MENU_PAD, MENU_PX};
use crate::slot_chrome::{opening, MOUTH_H};
use crate::text;
use slot_store::{Platform, Scale, Stretch};

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum QuickRow {
    FastForward,
    FastForwardSound,
    Screen,
    Rumble,
    /// Whether a game shows its frames a second in a corner.
    ShowFps,
    /// Which BIOS files each system's games need, and whether they are on the card.
    Bios,
    /// Whether the D-pad moves the left stick in a game.
    DpadStick,
    /// Which of the device's buttons press each of the game's.
    Controls,
    DateTime,
    /// The time zone, where BaseOS has `timedatectl` to set it.
    TimeZone,
    Clock,
    /// Whether the menus click and clack.
    MenuSounds,
    /// Whether the menus nudge the rumble motor.
    Haptics,
    /// Whether the analog stick LED ring is lit (where the handheld has one), and its effect.
    StickLed,
    /// Color for Solid / Breath / Pulse / Reactive stick LED effects (Left/Right presets, A opens visual color picker).
    StickLedColor,
    /// Opens the Custom Cycle color sequence editor.
    StickLedSequence,
    /// Whether the sound follows the picture onto a TV.
    TvSound,
    About,
    Game,
    EjectSave,
    Turbo,
    Rewind,
    GbPalettes,
    RunAhead,
    Theme,
    BootLogo,
    Hostname,
    SleepAfter,
    PowerOffAfter,
    Wallpaper,
    General,
    Recents,
    ShowHidden,
    ShowTitles,
    BatteryDisplay,
    /// Whether the left stick presses the d-pad.
    LeftStick,
    /// How much the colours are boosted, menus and game alike.
    Saturation,
    /// How much the picture's contrast is boosted.
    Contrast,
    /// Saturation from the in-game Screen page.
    PlaySaturation,
    /// Contrast from the in-game Screen page.
    PlayContrast,
    /// Frame blending for the game playing, from the in-game Screen page.
    Blending,
    WallpaperTint,
    Resume,
    States,
    /// Older copies of the game's save, to go back to.
    SaveBackups,
    Settings,
    ExitGame,
    PlayScreen,
    PlayGameplay,
    Shader,
    ShaderParams,
    ColourCorrection,
    Palette,
    Bezel,
    Scale,
    Stretch,
    /// Which disc of a multi-disc game is in the drive.
    Disc,
    /// The game's cheats, from its `.cht` file, to switch on and off.
    Cheats,
    Network,
    Wifi,
    WifiNetworks,
    Bluetooth,
    BtDevices,
    /// The screen mirrored to a Chromecast.
    Cast,
    /// Cast, from the menu over a game.
    PlayCast,
    /// SSH, file sharing, Tailscale and the VPN.
    Services,
    /// unslot's and BaseOS's updates.
    Updates,
    /// The cores that do not come with unslot, to download.
    Cores,
    /// Whether the downloaded cores update themselves once the Wi-Fi is up.
    AutoCores,
    /// What goes over the internet: uploads, updates, cores, art and achievements.
    Online,
    /// Whether missing labels are looked for while the lid is shut and the Wi-Fi is up.
    ArtAsleep,
    /// A page a phone opens to send a wallpaper or a game.
    Upload,
    /// Labels for the card's games, found online.
    GameArt,
    /// Signing in to a RomM server, its games, and whether art comes from it.
    Romm,
    /// Signing in to RetroAchievements, or out.
    Achievements,
    /// 3D Trophy Room displaying cached RetroAchievements sets and unlocks.
    TrophyRoom,
    /// Local playtime summary and game rankings.
    Playtime,
    /// Onboard Cart Studio for customizing a cartridge's shell, finish, and label.
    CartStudio,
    /// Linking and syncing playtime with RetroShelf.
    Retroshelf,
    /// Kiosk lock settings: PIN/password, system/game restrictions, and ESRB limit.
    Kiosk,
    /// Whether RetroAchievements runs in hardcore.
    Hardcore,
    /// Restart, Shut Down and Reload unslot.
    Power,
    Restart,
    ShutDown,
    /// Starts slot again, without restarting the device.
    Reload,
    /// A platform's own page under Screen, and the rows on it.
    ScreenOf(Platform),
    ShaderOf(Platform),
    ShaderParamsOf(Platform),
    ColourCorrectionOf(Platform),
    BezelOf(Platform),
    BlendingOf(Platform),
    ScaleOf(Platform),
    StretchOf(Platform),
}

/// The rows that are the same whatever the platform, in index order.
const GENERIC: [QuickRow; 85] = [
    QuickRow::FastForward,
    QuickRow::FastForwardSound,
    QuickRow::Screen,
    QuickRow::Rumble,
    QuickRow::DateTime,
    QuickRow::TimeZone,
    QuickRow::Clock,
    QuickRow::About,
    QuickRow::Game,
    QuickRow::EjectSave,
    QuickRow::Turbo,
    QuickRow::Rewind,
    QuickRow::GbPalettes,
    QuickRow::RunAhead,
    QuickRow::Theme,
    QuickRow::Wallpaper,
    QuickRow::General,
    QuickRow::Recents,
    QuickRow::ShowHidden,
    QuickRow::ShowTitles,
    QuickRow::WallpaperTint,
    QuickRow::Resume,
    QuickRow::States,
    QuickRow::Settings,
    QuickRow::ExitGame,
    QuickRow::PlayScreen,
    QuickRow::PlayGameplay,
    QuickRow::Shader,
    QuickRow::ShaderParams,
    QuickRow::ColourCorrection,
    QuickRow::Palette,
    QuickRow::Bezel,
    QuickRow::Scale,
    QuickRow::Stretch,
    QuickRow::Disc,
    QuickRow::Network,
    QuickRow::Wifi,
    QuickRow::WifiNetworks,
    QuickRow::Bluetooth,
    QuickRow::BtDevices,
    QuickRow::Services,
    QuickRow::Updates,
    QuickRow::Cores,
    QuickRow::GameArt,
    QuickRow::Romm,
    QuickRow::MenuSounds,
    QuickRow::Haptics,
    QuickRow::StickLed,
    QuickRow::StickLedColor,
    QuickRow::StickLedSequence,
    QuickRow::Power,
    QuickRow::Restart,
    QuickRow::ShutDown,
    QuickRow::Reload,
    QuickRow::Achievements,
    QuickRow::TrophyRoom,
    QuickRow::Playtime,
    QuickRow::CartStudio,
    QuickRow::Retroshelf,
    QuickRow::Kiosk,
    QuickRow::Cast,
    QuickRow::PlayCast,
    QuickRow::TvSound,
    QuickRow::DpadStick,
    QuickRow::Controls,
    QuickRow::AutoCores,
    QuickRow::Upload,
    QuickRow::Online,
    QuickRow::ArtAsleep,
    QuickRow::Hardcore,
    QuickRow::BatteryDisplay,
    QuickRow::LeftStick,
    QuickRow::Saturation,
    QuickRow::Contrast,
    QuickRow::PlaySaturation,
    QuickRow::PlayContrast,
    QuickRow::Blending,
    QuickRow::BootLogo,
    QuickRow::Hostname,
    QuickRow::SleepAfter,
    QuickRow::PowerOffAfter,
    QuickRow::ShowFps,
    QuickRow::Bios,
    QuickRow::Cheats,
    QuickRow::SaveBackups,
];

/// How many rows each platform has of its own: page, shader, shader parameters, colour correction,
/// bezel, frame blending, scale, and stretch.
const PER_PLATFORM: usize = 8;

/// The order the Screen page lists the platforms in, which is not the shelves' order.
const SCREEN_ORDER: [Platform; Platform::COUNT] = [
    Platform::Gba,
    Platform::Gbc,
    Platform::Gb,
    Platform::Nes,
    Platform::Snes,
    Platform::Genesis,
    Platform::MasterSystem,
    Platform::GameGear,
    Platform::PcEngine,
    Platform::NeoGeoPocket,
    Platform::WonderSwan,
    Platform::Lynx,
    Platform::PlayStation,
    Platform::Arcade,
    Platform::Cps1,
    Platform::Cps2,
    Platform::Cps3,
    Platform::NeoGeo,
    Platform::NeoGeoCd,
    Platform::Fds,
    Platform::Nintendo64,
    Platform::VirtualBoy,
    Platform::PokemonMini,
    Platform::GameAndWatch,
    Platform::Sega32x,
    Platform::SegaCd,
    Platform::Sg1000,
    Platform::Dreamcast,
    Platform::PcEngineCd,
    Platform::SuperGrafx,
    Platform::PcFx,
    Platform::Atari2600,
    Platform::Atari5200,
    Platform::Atari7800,
    Platform::Atari800,
    Platform::AtariSt,
    Platform::ColecoVision,
    Platform::Intellivision,
    Platform::Vectrex,
    Platform::Odyssey2,
    Platform::ChannelF,
    Platform::Supervision,
    Platform::MegaDuck,
    Platform::Msx,
    Platform::Commodore64,
    Platform::Amiga,
    Platform::ZxSpectrum,
    Platform::AmstradCpc,
    Platform::Dos,
    Platform::Pc98,
    Platform::X68000,
    Platform::ScummVm,
    Platform::Pico8,
    Platform::Tic80,
    Platform::Psp,
    Platform::Nds,
    Platform::Ports,
    Platform::Apps,
];

impl QuickRow {
    pub const COUNT: usize = GENERIC.len() + PER_PLATFORM * Platform::COUNT;

    /// Every row, each at its own `index`.
    pub const ALL: [QuickRow; QuickRow::COUNT] = {
        let mut all = [QuickRow::FastForward; QuickRow::COUNT];
        let mut i = 0;
        while i < GENERIC.len() {
            all[i] = GENERIC[i];
            i += 1;
        }
        let mut p = 0;
        while p < Platform::COUNT {
            let platform = Platform::ALL[p];
            let at = GENERIC.len() + p;
            all[at] = QuickRow::ScreenOf(platform);
            all[at + Platform::COUNT] = QuickRow::ShaderOf(platform);
            all[at + 2 * Platform::COUNT] = QuickRow::ShaderParamsOf(platform);
            all[at + 3 * Platform::COUNT] = QuickRow::ColourCorrectionOf(platform);
            all[at + 4 * Platform::COUNT] = QuickRow::BezelOf(platform);
            all[at + 5 * Platform::COUNT] = QuickRow::BlendingOf(platform);
            all[at + 6 * Platform::COUNT] = QuickRow::ScaleOf(platform);
            all[at + 7 * Platform::COUNT] = QuickRow::StretchOf(platform);
            p += 1;
        }
        all
    };

    pub const MAIN: [QuickRow; 9] = [
        QuickRow::General,
        QuickRow::Screen,
        QuickRow::Game,
        QuickRow::Network,
        QuickRow::Online,
        QuickRow::CartStudio,
        QuickRow::Playtime,
        QuickRow::Power,
        QuickRow::About,
    ];

    // Each settings page lists what left and right change first, by name, then what opens.
    pub const POWER: [QuickRow; 5] = [
        QuickRow::PowerOffAfter,
        QuickRow::SleepAfter,
        QuickRow::Restart,
        QuickRow::ShutDown,
        QuickRow::Reload,
    ];

    pub const NETWORK: [QuickRow; 7] = [
        QuickRow::Bluetooth,
        QuickRow::Wifi,
        QuickRow::WifiNetworks,
        QuickRow::BtDevices,
        QuickRow::Cast,
        QuickRow::Services,
        QuickRow::Hostname,
    ];

    pub const ONLINE: [QuickRow; 11] = [
        QuickRow::ArtAsleep,
        QuickRow::AutoCores,
        QuickRow::Upload,
        QuickRow::GameArt,
        QuickRow::Romm,
        QuickRow::Achievements,
        QuickRow::TrophyRoom,
        QuickRow::Retroshelf,
        QuickRow::Updates,
        QuickRow::Cores,
        QuickRow::Bios,
    ];

    pub const GENERAL: [QuickRow; 20] = [
        QuickRow::BatteryDisplay,
        QuickRow::BootLogo,
        QuickRow::Clock,
        QuickRow::Contrast,
        QuickRow::ShowTitles,
        QuickRow::Haptics,
        QuickRow::MenuSounds,
        QuickRow::Recents,
        QuickRow::Saturation,
        QuickRow::ShowHidden,
        QuickRow::TvSound,
        QuickRow::StickLed,
        QuickRow::StickLedColor,
        QuickRow::StickLedSequence,
        QuickRow::Theme,
        QuickRow::Wallpaper,
        QuickRow::WallpaperTint,
        QuickRow::DateTime,
        QuickRow::TimeZone,
        QuickRow::Kiosk,
    ];

    pub const GAME: [QuickRow; 13] = [
        QuickRow::EjectSave,
        QuickRow::DpadStick,
        QuickRow::Disc,
        QuickRow::FastForward,
        QuickRow::FastForwardSound,
        QuickRow::Hardcore,
        QuickRow::LeftStick,
        QuickRow::Rewind,
        QuickRow::Rumble,
        QuickRow::RunAhead,
        QuickRow::ShowFps,
        QuickRow::Turbo,
        QuickRow::Controls,
    ];

    pub const PLAY: [QuickRow; 7] = [
        QuickRow::Resume,
        QuickRow::States,
        QuickRow::SaveBackups,
        QuickRow::Cheats,
        QuickRow::Settings,
        QuickRow::PlayCast,
        QuickRow::ExitGame,
    ];

    pub const SETTINGS: [QuickRow; 2] = [QuickRow::PlayScreen, QuickRow::PlayGameplay];

    pub const PLAY_SCREEN: [QuickRow; 10] = [
        QuickRow::Bezel,
        QuickRow::ColourCorrection,
        QuickRow::PlayContrast,
        QuickRow::Blending,
        QuickRow::Palette,
        QuickRow::PlaySaturation,
        QuickRow::Scale,
        QuickRow::Shader,
        QuickRow::Stretch,
        QuickRow::ShaderParams,
    ];

    /// The Screen page: one row for each platform (including Ports and Apps, so any shelf can be
    /// hidden or shown with X).
    pub fn screen_page() -> Vec<QuickRow> {
        SCREEN_ORDER.into_iter().map(QuickRow::ScreenOf).collect()
    }

    /// A platform's page under Screen.
    pub fn screen_of(platform: Platform) -> Vec<QuickRow> {
        let mut rows = vec![QuickRow::BezelOf(platform)];
        if platform.spec().colour_correction {
            rows.push(QuickRow::ColourCorrectionOf(platform));
        }
        rows.push(QuickRow::BlendingOf(platform));
        if platform.spec().palettes {
            rows.push(QuickRow::GbPalettes);
        }
        if !platform.spec().native {
            rows.push(QuickRow::ScaleOf(platform));
        }
        rows.push(QuickRow::ShaderOf(platform));
        rows.push(QuickRow::StretchOf(platform));
        rows.push(QuickRow::ShaderParamsOf(platform));
        rows
    }

    pub fn index(self) -> usize {
        let own = |kind: usize, p: Platform| GENERIC.len() + kind * Platform::COUNT + p.index();
        match self {
            QuickRow::ScreenOf(p) => own(0, p),
            QuickRow::ShaderOf(p) => own(1, p),
            QuickRow::ShaderParamsOf(p) => own(2, p),
            QuickRow::ColourCorrectionOf(p) => own(3, p),
            QuickRow::BezelOf(p) => own(4, p),
            QuickRow::BlendingOf(p) => own(5, p),
            QuickRow::ScaleOf(p) => own(6, p),
            QuickRow::StretchOf(p) => own(7, p),
            row => GENERIC
                .iter()
                .position(|r| *r == row)
                .expect("every row without a platform is in GENERIC"),
        }
    }

    /// The platform a row belongs to, for the rows that belong to one.
    pub fn platform(self) -> Option<Platform> {
        match self {
            QuickRow::ScreenOf(p)
            | QuickRow::ShaderOf(p)
            | QuickRow::ShaderParamsOf(p)
            | QuickRow::ColourCorrectionOf(p)
            | QuickRow::BezelOf(p)
            | QuickRow::BlendingOf(p)
            | QuickRow::ScaleOf(p)
            | QuickRow::StretchOf(p) => Some(p),
            QuickRow::GbPalettes => Platform::ALL.into_iter().find(|p| p.spec().palettes),
            _ => None,
        }
    }

    pub fn page(self) -> Vec<QuickRow> {
        match self {
            QuickRow::ScreenOf(_) => QuickRow::screen_page(),
            QuickRow::ShaderOf(_)
            | QuickRow::ShaderParamsOf(_)
            | QuickRow::ColourCorrectionOf(_)
            | QuickRow::BezelOf(_)
            | QuickRow::BlendingOf(_)
            | QuickRow::ScaleOf(_)
            | QuickRow::StretchOf(_)
            | QuickRow::GbPalettes => match self.platform() {
                Some(p) => QuickRow::screen_of(p),
                None => QuickRow::MAIN.to_vec(),
            },
            QuickRow::Disc
            | QuickRow::FastForward
            | QuickRow::FastForwardSound
            | QuickRow::Rewind
            | QuickRow::RunAhead
            | QuickRow::Turbo
            | QuickRow::Rumble
            | QuickRow::ShowFps
            | QuickRow::DpadStick
            | QuickRow::LeftStick
            | QuickRow::Controls
            | QuickRow::EjectSave
            | QuickRow::Hardcore => QuickRow::GAME.to_vec(),
            QuickRow::Wallpaper
            | QuickRow::WallpaperTint
            | QuickRow::DateTime
            | QuickRow::TimeZone
            | QuickRow::Clock
            | QuickRow::MenuSounds
            | QuickRow::Haptics
            | QuickRow::StickLed
            | QuickRow::StickLedColor
            | QuickRow::StickLedSequence
            | QuickRow::TvSound
            | QuickRow::Theme
            | QuickRow::BootLogo
            | QuickRow::Recents
            | QuickRow::ShowHidden
            | QuickRow::ShowTitles
            | QuickRow::BatteryDisplay
            | QuickRow::Saturation
            | QuickRow::Contrast
            | QuickRow::Kiosk => QuickRow::GENERAL.to_vec(),
            QuickRow::Resume
            | QuickRow::States
            | QuickRow::SaveBackups
            | QuickRow::Cheats
            | QuickRow::Settings
            | QuickRow::PlayCast
            | QuickRow::ExitGame => QuickRow::PLAY.to_vec(),
            QuickRow::PlayScreen | QuickRow::PlayGameplay => QuickRow::SETTINGS.to_vec(),
            QuickRow::Wifi
            | QuickRow::WifiNetworks
            | QuickRow::Bluetooth
            | QuickRow::BtDevices
            | QuickRow::Cast
            | QuickRow::Hostname
            | QuickRow::Services => QuickRow::NETWORK.to_vec(),
            QuickRow::Upload
            | QuickRow::GameArt
            | QuickRow::Romm
            | QuickRow::ArtAsleep
            | QuickRow::Achievements
            | QuickRow::TrophyRoom
            | QuickRow::Retroshelf
            | QuickRow::Updates
            | QuickRow::Cores
            | QuickRow::Bios
            | QuickRow::AutoCores => QuickRow::ONLINE.to_vec(),
            QuickRow::SleepAfter
            | QuickRow::PowerOffAfter
            | QuickRow::Restart
            | QuickRow::ShutDown
            | QuickRow::Reload => QuickRow::POWER.to_vec(),
            QuickRow::Shader
            | QuickRow::ShaderParams
            | QuickRow::ColourCorrection
            | QuickRow::Palette
            | QuickRow::Bezel
            | QuickRow::Scale
            | QuickRow::Stretch
            | QuickRow::Blending
            | QuickRow::PlaySaturation
            | QuickRow::PlayContrast => QuickRow::PLAY_SCREEN.to_vec(),
            _ => QuickRow::MAIN.to_vec(),
        }
    }

    pub fn parent(self) -> Option<QuickRow> {
        match self.page()[0] {
            QuickRow::ScreenOf(_) => Some(QuickRow::Screen),
            QuickRow::BezelOf(p) => Some(QuickRow::ScreenOf(p)),
            QuickRow::EjectSave => Some(QuickRow::Game),
            QuickRow::Bluetooth => Some(QuickRow::Network),
            QuickRow::ArtAsleep => Some(QuickRow::Online),
            QuickRow::PowerOffAfter => Some(QuickRow::Power),
            QuickRow::BatteryDisplay => Some(QuickRow::General),
            QuickRow::PlayScreen => Some(QuickRow::Settings),
            QuickRow::Bezel => Some(QuickRow::PlayScreen),
            _ => None,
        }
    }

    pub fn parent_in_game(self) -> Option<QuickRow> {
        match self.parent() {
            Some(QuickRow::Game) => Some(QuickRow::PlayGameplay),
            parent => parent,
        }
    }

    pub fn centred(self) -> bool {
        let page = self.page();
        page == QuickRow::MAIN || page == QuickRow::PLAY || page == QuickRow::SETTINGS
    }

    pub fn child(self) -> Option<QuickRow> {
        match self {
            QuickRow::Screen => Some(QuickRow::screen_page()[0]),
            QuickRow::Game => Some(QuickRow::GAME[0]),
            QuickRow::General => Some(QuickRow::GENERAL[0]),
            QuickRow::Settings => Some(QuickRow::SETTINGS[0]),
            QuickRow::PlayScreen => Some(QuickRow::PLAY_SCREEN[0]),
            QuickRow::PlayGameplay => Some(QuickRow::GAME[0]),
            QuickRow::Network => Some(QuickRow::NETWORK[0]),
            QuickRow::Online => Some(QuickRow::ONLINE[0]),
            QuickRow::Power => Some(QuickRow::POWER[0]),
            QuickRow::ScreenOf(p) if !matches!(p, Platform::Ports | Platform::Apps) => {
                Some(QuickRow::screen_of(p)[0])
            }
            _ => None,
        }
    }

    pub fn shown(self, hidden: &[QuickRow]) -> Vec<QuickRow> {
        self.page()
            .into_iter()
            .filter(|r| !hidden.contains(r))
            .collect()
    }

    pub fn position(self, hidden: &[QuickRow]) -> usize {
        self.shown(hidden)
            .iter()
            .position(|r| *r == self)
            .unwrap_or(0)
    }

    pub fn label(self) -> &'static str {
        match self {
            QuickRow::BootLogo => "Boot Logo",
            QuickRow::Hostname => "Hostname",
            QuickRow::SleepAfter => "Sleep After",
            QuickRow::PowerOffAfter => "Power Off After",
            QuickRow::FastForward => "Fast Forward",
            QuickRow::FastForwardSound => "Fast Forward Sound",
            QuickRow::Screen => "Screen",
            QuickRow::Rumble => "Rumble",
            QuickRow::ShowFps => "Show FPS",
            QuickRow::Bios => "BIOS",
            QuickRow::DpadStick => "D-Pad as Stick",
            QuickRow::Controls => "Controls",
            QuickRow::DateTime => "Date & Time",
            QuickRow::TimeZone => "Time Zone",
            QuickRow::Clock => "Clock",
            QuickRow::MenuSounds => "Menu Sounds",
            QuickRow::Haptics => "Haptics",
            QuickRow::StickLed => "Stick LED",
            QuickRow::StickLedColor => "Stick LED Color",
            QuickRow::StickLedSequence => "Stick LED Sequence",
            QuickRow::TvSound => "Sound on TV",
            QuickRow::About => "About",
            QuickRow::Game => "Gameplay",
            QuickRow::EjectSave => "Auto Save on Eject",
            QuickRow::Turbo => "Turbo Buttons",
            QuickRow::Rewind => "Rewind",
            QuickRow::GbPalettes => "Palettes",
            QuickRow::RunAhead => "Run-Ahead",
            QuickRow::Theme => "Theme",
            QuickRow::Wallpaper => "Wallpaper",
            QuickRow::General => "General",
            QuickRow::Recents => "Recents",
            QuickRow::ShowHidden => "Show Hidden Games",
            QuickRow::ShowTitles => "Game Titles",
            QuickRow::BatteryDisplay => "Battery Display",
            QuickRow::LeftStick => "Left Stick as D-Pad",
            QuickRow::Saturation | QuickRow::PlaySaturation => "Saturation",
            QuickRow::Contrast | QuickRow::PlayContrast => "Contrast",
            QuickRow::WallpaperTint => "Wallpaper Tint",
            QuickRow::Resume => "Resume",
            QuickRow::States => "States",
            QuickRow::SaveBackups => "Save Backups",
            QuickRow::Settings => "Settings",
            QuickRow::ExitGame => "Exit Game",
            QuickRow::PlayScreen => "Screen",
            QuickRow::PlayGameplay => "Gameplay",
            QuickRow::Shader | QuickRow::ShaderOf(_) => "Shader",
            QuickRow::ShaderParams | QuickRow::ShaderParamsOf(_) => "Shader Parameters",
            QuickRow::ColourCorrection | QuickRow::ColourCorrectionOf(_) => "Color Correction",
            QuickRow::Palette => "Palette",
            QuickRow::Bezel | QuickRow::BezelOf(_) => "Bezel",
            QuickRow::Blending | QuickRow::BlendingOf(_) => "Frame Blending",
            QuickRow::Scale | QuickRow::ScaleOf(_) => "Scale",
            QuickRow::Stretch | QuickRow::StretchOf(_) => "Stretch",
            QuickRow::ScreenOf(p) => p.name(),
            QuickRow::Disc => "Disc",
            QuickRow::Cheats => "Cheats",
            QuickRow::Network => "Network",
            QuickRow::Wifi => "Wi-Fi",
            QuickRow::WifiNetworks => "Networks",
            QuickRow::Bluetooth => "Bluetooth",
            QuickRow::BtDevices => "Devices",
            QuickRow::Cast | QuickRow::PlayCast => "Cast",
            QuickRow::Services => "Services",
            QuickRow::Updates => "Updates",
            QuickRow::Cores => "Cores",
            QuickRow::AutoCores => "Auto-Update Cores",
            QuickRow::Online => "Online",
            QuickRow::ArtAsleep => "Art While Asleep",
            QuickRow::Upload => "Upload from Phone",
            QuickRow::GameArt => "Game Art",
            QuickRow::Romm => "RomM",
            QuickRow::Achievements => "RetroAchievements",
            QuickRow::TrophyRoom => "Trophy Room",
            QuickRow::Playtime => "Playtime",
            QuickRow::CartStudio => "Cart Studio",
            QuickRow::Retroshelf => "RetroShelf",
            QuickRow::Kiosk => "Kiosk Mode",
            QuickRow::Hardcore => "Hardcore Achievements",
            QuickRow::Power => "Power",
            QuickRow::Restart => "Restart",
            QuickRow::ShutDown => "Shut Down",
            QuickRow::Reload => "Reload unslot",
        }
    }

    pub fn opens(self) -> bool {
        matches!(
            self,
            QuickRow::DateTime
                | QuickRow::TimeZone
                | QuickRow::Hostname
                | QuickRow::Controls
                | QuickRow::Cheats
                | QuickRow::About
                | QuickRow::Screen
                | QuickRow::Game
                | QuickRow::General
                | QuickRow::Kiosk
                | QuickRow::StickLedSequence
                | QuickRow::Resume
                | QuickRow::States
                | QuickRow::SaveBackups
                | QuickRow::Settings
                | QuickRow::ExitGame
                | QuickRow::PlayScreen
                | QuickRow::PlayGameplay
                | QuickRow::ShaderParams
                | QuickRow::ShaderParamsOf(_)
                | QuickRow::Network
                | QuickRow::Online
                | QuickRow::WifiNetworks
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
                | QuickRow::Playtime
                | QuickRow::CartStudio
                | QuickRow::Retroshelf
                | QuickRow::Power
                | QuickRow::Restart
                | QuickRow::ShutDown
                | QuickRow::Reload
        ) || matches!(self, QuickRow::ScreenOf(p) if !matches!(p, Platform::Ports | Platform::Apps))
    }

    pub fn up(self, hidden: &[QuickRow]) -> QuickRow {
        let rows = self.shown(hidden);
        rows[(self.position(hidden) + rows.len() - 1) % rows.len()]
    }

    pub fn down(self, hidden: &[QuickRow]) -> QuickRow {
        let rows = self.shown(hidden);
        rows[(self.position(hidden) + 1) % rows.len()]
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum QuickValue {
    Speed1_5,
    Speed2,
    Speed3,
    Speed4,
    Speed6,
    On,
    Off,
    Lcd3x,
    Grid,
    Dot,
    Simpletex,
    Frames1,
    Dark,
    Light,
    Show,
    Hide,
    Low,
    Medium,
    High,
    Disc1,
    Disc2,
    Disc3,
    Disc4,
    Disc5,
    Hours24,
    Hours12,
    Both,
    Icon,
    Percentage,
    Level1,
    Level2,
    Level3,
    Level4,
    Level5,
    Level6,
    Level7,
    Level8,
    Level9,
    Mix,
    Ghosting,
    SpScreen,
    Integer,
    Fit,
    FullScreen,
    Classic,
    Min1,
    Min3,
    Min5,
    Min10,
    Min30,
    Never,
    Rainbow,
    Cycle,
    Solid,
    Breath,
    Pulse,
    Reactive,
    CustomCycle,
    Ice,
    White,
    Red,
    Orange,
    Amber,
    Green,
    Cyan,
    Blue,
    Purple,
    Magenta,
    Warm,
    Custom,
}

impl QuickValue {
    pub const ALL: [QuickValue; 70] = [
        QuickValue::Speed1_5,
        QuickValue::Speed2,
        QuickValue::Speed3,
        QuickValue::Speed4,
        QuickValue::Speed6,
        QuickValue::On,
        QuickValue::Off,
        QuickValue::Lcd3x,
        QuickValue::Grid,
        QuickValue::Dot,
        QuickValue::Simpletex,
        QuickValue::Frames1,
        QuickValue::Dark,
        QuickValue::Light,
        QuickValue::Show,
        QuickValue::Hide,
        QuickValue::Low,
        QuickValue::Medium,
        QuickValue::High,
        QuickValue::Disc1,
        QuickValue::Disc2,
        QuickValue::Disc3,
        QuickValue::Disc4,
        QuickValue::Disc5,
        QuickValue::Hours24,
        QuickValue::Hours12,
        QuickValue::Both,
        QuickValue::Icon,
        QuickValue::Percentage,
        QuickValue::Level1,
        QuickValue::Level2,
        QuickValue::Level3,
        QuickValue::Level4,
        QuickValue::Level5,
        QuickValue::Level6,
        QuickValue::Level7,
        QuickValue::Level8,
        QuickValue::Level9,
        QuickValue::Mix,
        QuickValue::Ghosting,
        QuickValue::SpScreen,
        QuickValue::Integer,
        QuickValue::Fit,
        QuickValue::FullScreen,
        QuickValue::Classic,
        QuickValue::Min1,
        QuickValue::Min3,
        QuickValue::Min5,
        QuickValue::Min10,
        QuickValue::Min30,
        QuickValue::Never,
        QuickValue::Rainbow,
        QuickValue::Cycle,
        QuickValue::Solid,
        QuickValue::Breath,
        QuickValue::Pulse,
        QuickValue::Reactive,
        QuickValue::CustomCycle,
        QuickValue::Ice,
        QuickValue::White,
        QuickValue::Red,
        QuickValue::Orange,
        QuickValue::Amber,
        QuickValue::Green,
        QuickValue::Cyan,
        QuickValue::Blue,
        QuickValue::Purple,
        QuickValue::Magenta,
        QuickValue::Warm,
        QuickValue::Custom,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn text(self) -> &'static str {
        match self {
            QuickValue::Min1 => "1 min",
            QuickValue::Min3 => "3 min",
            QuickValue::Min5 => "5 min",
            QuickValue::Min10 => "10 min",
            QuickValue::Min30 => "30 min",
            QuickValue::Never => "Never",
            QuickValue::Speed1_5 => "1.5×",
            QuickValue::Speed2 => "2×",
            QuickValue::Speed3 => "3×",
            QuickValue::Speed4 => "4×",
            QuickValue::Speed6 => "6×",
            QuickValue::On => "On",
            QuickValue::Off => "Off",
            QuickValue::Lcd3x => "LCD3x",
            QuickValue::Grid => "Grid",
            QuickValue::Dot => "Dot",
            QuickValue::Simpletex => "Simpletex",
            QuickValue::Frames1 => "1 Frame",
            QuickValue::Dark => "Dark",
            QuickValue::Light => "Light",
            QuickValue::Show => "Show",
            QuickValue::Hide => "Hide",
            QuickValue::Low => "25%",
            QuickValue::Medium => "45%",
            QuickValue::High => "65%",
            QuickValue::Disc1 => "Disc 1",
            QuickValue::Disc2 => "Disc 2",
            QuickValue::Disc3 => "Disc 3",
            QuickValue::Disc4 => "Disc 4",
            QuickValue::Disc5 => "Disc 5",
            QuickValue::Hours24 => "24-Hour",
            QuickValue::Hours12 => "12-Hour",
            QuickValue::Both => "Both",
            QuickValue::Icon => "Icon",
            QuickValue::Percentage => "Percentage",
            QuickValue::Level1 => "1",
            QuickValue::Level2 => "2",
            QuickValue::Level3 => "3",
            QuickValue::Level4 => "4",
            QuickValue::Level5 => "5",
            QuickValue::Level6 => "6",
            QuickValue::Level7 => "7",
            QuickValue::Level8 => "8",
            QuickValue::Level9 => "9",
            QuickValue::Mix => "Mix",
            QuickValue::Ghosting => "Ghosting",
            QuickValue::SpScreen => "SP Screen",
            QuickValue::Integer => "Integer",
            QuickValue::Fit => "Fit",
            QuickValue::FullScreen => "Full Screen",
            QuickValue::Classic => "Classic",
            QuickValue::Rainbow => "Rainbow",
            QuickValue::Cycle => "Cycle",
            QuickValue::Solid => "Solid",
            QuickValue::Breath => "Breath",
            QuickValue::Pulse => "Pulse",
            QuickValue::Reactive => "Reactive",
            QuickValue::CustomCycle => "Custom Cycle",
            QuickValue::Ice => "Ice",
            QuickValue::White => "White",
            QuickValue::Red => "Red",
            QuickValue::Orange => "Orange",
            QuickValue::Amber => "Amber",
            QuickValue::Green => "Green",
            QuickValue::Cyan => "Cyan",
            QuickValue::Blue => "Blue",
            QuickValue::Purple => "Purple",
            QuickValue::Magenta => "Magenta",
            QuickValue::Warm => "Warm",
            QuickValue::Custom => "Custom",
        }
    }

    pub fn stick_led(mode: slot_store::StickLedMode) -> QuickValue {
        match mode {
            slot_store::StickLedMode::Off => QuickValue::Off,
            slot_store::StickLedMode::Rainbow => QuickValue::Rainbow,
            slot_store::StickLedMode::Cycle => QuickValue::Cycle,
            slot_store::StickLedMode::Solid => QuickValue::Solid,
            slot_store::StickLedMode::Breath => QuickValue::Breath,
            slot_store::StickLedMode::Pulse => QuickValue::Pulse,
            slot_store::StickLedMode::Reactive => QuickValue::Reactive,
            slot_store::StickLedMode::CustomCycle => QuickValue::CustomCycle,
        }
    }

    pub fn stick_led_color(color: slot_store::StickLedColor) -> QuickValue {
        match color {
            slot_store::StickLedColor::Ice => QuickValue::Ice,
            slot_store::StickLedColor::White => QuickValue::White,
            slot_store::StickLedColor::Red => QuickValue::Red,
            slot_store::StickLedColor::Orange => QuickValue::Orange,
            slot_store::StickLedColor::Amber => QuickValue::Amber,
            slot_store::StickLedColor::Green => QuickValue::Green,
            slot_store::StickLedColor::Cyan => QuickValue::Cyan,
            slot_store::StickLedColor::Blue => QuickValue::Blue,
            slot_store::StickLedColor::Purple => QuickValue::Purple,
            slot_store::StickLedColor::Magenta => QuickValue::Magenta,
            slot_store::StickLedColor::Warm => QuickValue::Warm,
            slot_store::StickLedColor::Custom(_) => QuickValue::Custom,
        }
    }

    pub fn scale(scale: Scale) -> QuickValue {
        match scale {
            Scale::SpFrame => QuickValue::SpScreen,
            Scale::Integer => QuickValue::Integer,
            Scale::Fit => QuickValue::Fit,
            Scale::FullScreen => QuickValue::FullScreen,
        }
    }

    pub fn stretch(stretch: Stretch) -> QuickValue {
        match stretch {
            Stretch::Classic => QuickValue::Classic,
            Stretch::FullScreen => QuickValue::FullScreen,
        }
    }

    /// The disc at `index`, counting from 0, for the most discs a game comes on.
    pub fn disc(index: u32) -> Option<QuickValue> {
        [
            QuickValue::Disc1,
            QuickValue::Disc2,
            QuickValue::Disc3,
            QuickValue::Disc4,
            QuickValue::Disc5,
        ]
        .get(index as usize)
        .copied()
    }

    /// A fast-forward speed, in quarters of a frame a present; 0 is off.
    pub fn speed(quarters: u8) -> Option<QuickValue> {
        match quarters {
            0 => Some(QuickValue::Off),
            6 => Some(QuickValue::Speed1_5),
            8 => Some(QuickValue::Speed2),
            12 => Some(QuickValue::Speed3),
            16 => Some(QuickValue::Speed4),
            24 => Some(QuickValue::Speed6),
            _ => None,
        }
    }

    pub fn frames(frames: u8) -> Option<QuickValue> {
        match frames {
            0 => Some(QuickValue::Off),
            1 => Some(QuickValue::Frames1),
            _ => None,
        }
    }

    /// A step from 0 to 9, 0 showing as Off.
    pub fn level(step: u8) -> Option<QuickValue> {
        [
            QuickValue::Off,
            QuickValue::Level1,
            QuickValue::Level2,
            QuickValue::Level3,
            QuickValue::Level4,
            QuickValue::Level5,
            QuickValue::Level6,
            QuickValue::Level7,
            QuickValue::Level8,
            QuickValue::Level9,
        ]
        .get(usize::from(step))
        .copied()
    }

    pub fn flag(on: bool) -> QuickValue {
        if on {
            QuickValue::On
        } else {
            QuickValue::Off
        }
    }
}

pub const QUICK_PITCH: f32 = 52.0;
pub const QUICK_EDGE: f32 = 32.0;
pub const QUICK_LABEL_X: f32 = 64.0;
const POINTER_GAP: f32 = 14.0;
const POINTER_SCALE: usize = 4;
const POINTER: [&str; 11] = [
    "X.......", "XX......", "XoX.....", "XooX....", "XoooX...", "XooooX..", "XoooX...", "XooX....",
    "XoX.....", "XX......", "X.......",
];
const POINTER_BLEED: u32 = 4;
const GROUND_SCRIM: f32 = 0.65;
const TYPE_DROP: f32 = 4.0;
const CARET_GAP: f32 = 14.0;
const CARET_PX: f32 = 24.0;
const LEGEND_Y: f32 = 427.0;
pub(crate) const DIM_INK: [u8; 3] = [0x9a, 0x9a, 0xa4];
const PANEL_GAP: f32 = 12.0;

const SCREEN_LABEL_MAX_W: f32 = OUT_W as f32 - QUICK_LABEL_X - QUICK_EDGE - 110.0;
const SCREEN_LABEL_MIN_PX: f32 = 18.0;

pub fn quick_label_face(row: QuickRow, lit: bool) -> UndoFace {
    let colour = if lit { MENU_INK } else { DIM_INK };
    match row {
        QuickRow::ScreenOf(_) => {
            quick_text_face_fit(row.label(), colour, SCREEN_LABEL_MAX_W, SCREEN_LABEL_MIN_PX)
        }
        _ => quick_text_face(row.label(), colour),
    }
}

fn cap_centre(label: &fontdue::Font, h: u32) -> f32 {
    match label.horizontal_line_metrics(MENU_PX) {
        Some(v) => {
            (h as f32 - v.new_line_size) / 2.0 + v.ascent
                - label.metrics('H', MENU_PX).height as f32 / 2.0
        }
        None => h as f32 / 2.0,
    }
}

pub fn quick_pointer_face() -> UndoFace {
    let s = POINTER_SCALE;
    let w = POINTER[0].len() * s;
    let h = (MENU_H + 2 * POINTER_BLEED) as usize;
    let centre = match text::label_font() {
        Some(label) => cap_centre(label, MENU_H),
        None => MENU_H as f32 / 2.0,
    } + POINTER_BLEED as f32;
    let tip = POINTER.len() / 2 * s + s / 2;
    let top = (centre - tip as f32).round() as usize;
    let mut rgba = vec![0u8; w * h * 4];
    for (y, row) in POINTER.iter().enumerate() {
        for (x, _) in row.chars().enumerate().filter(|(_, ch)| *ch != '.') {
            for py in top + y * s..top + (y + 1) * s {
                for px in x * s..(x + 1) * s {
                    let at = (py * w + px) * 4;
                    rgba[at..at + 4].copy_from_slice(&[
                        MENU_INK[0],
                        MENU_INK[1],
                        MENU_INK[2],
                        0xff,
                    ]);
                }
            }
        }
    }
    UndoFace {
        rgba,
        w: w as u32,
        h: h as u32,
    }
}

pub fn value_face(text: &str, lit: bool) -> UndoFace {
    quick_text_face(text, if lit { MENU_INK } else { DIM_INK })
}

pub(crate) fn quick_text_face(label: &str, colour: [u8; 3]) -> UndoFace {
    quick_text_face_fit(label, colour, OUT_W as f32, MENU_PX)
}

fn quick_text_face_fit(label: &str, colour: [u8; 3], max_w: f32, min_px: f32) -> UndoFace {
    let Some(font) = text::label_font() else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let layout = text::fit(font, label, max_w, 1, MENU_PX, min_px);
    let set = layout
        .lines
        .iter()
        .map(|l| text::line_width(font, l, layout.px, layout.tracking))
        .fold(0.0, f32::max);
    let w = set.ceil() as u32 + 2 * MENU_PAD;
    let mut rgba = vec![0u8; (w * MENU_H * 4) as usize];
    text::draw_centred(&mut rgba, w, MENU_H, &layout, colour);
    UndoFace { rgba, w, h: MENU_H }
}

pub fn quick_caret_face(right: bool) -> UndoFace {
    let glyph = if right { '\u{f0da}' } else { '\u{f0d9}' };
    let (Some(symbols), Some(label)) = (crate::icon::symbols_font(), text::label_font()) else {
        return UndoFace {
            rgba: Vec::new(),
            w: 0,
            h: 0,
        };
    };
    let (m, cov) = symbols.rasterize(glyph, CARET_PX);
    let (w, h) = (m.width as u32, MENU_H);
    let centre = cap_centre(label, h);
    let top = (centre - m.height as f32 / 2.0).round() as i32;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    for gy in 0..m.height {
        let y = top + gy as i32;
        if y < 0 || y >= h as i32 {
            continue;
        }
        for gx in 0..m.width {
            let at = ((y as u32 * w + gx as u32) * 4) as usize;
            let a = cov[gy * m.width + gx];
            rgba[at..at + 4].copy_from_slice(&[MENU_INK[0], MENU_INK[1], MENU_INK[2], a]);
        }
    }
    UndoFace { rgba, w, h }
}

pub fn quick_legend_faces(ink: [u8; 3]) -> [UndoFace; 7] {
    let hint = Some(ink);
    [
        with_hint(button_face(ButtonLegend::B), "Back", hint, true),
        with_hint(
            button_pair(ButtonLegend::Left, ButtonLegend::Right),
            "Change",
            hint,
            false,
        ),
        with_hint(button_face(ButtonLegend::A), "Open", hint, false),
        with_hint(button_face(ButtonLegend::B), "Resume", hint, true),
        with_hint(button_face(ButtonLegend::X), "Flip", hint, false),
        with_hint(button_face(ButtonLegend::X), "Hide", hint, false),
        with_hint(button_face(ButtonLegend::X), "Show", hint, false),
    ]
}

/// Cancel, Mode, Swap, Link, OK, Back, End Link.
pub fn link_button_legends(ink: [u8; 3]) -> Vec<UndoFace> {
    let hint = Some(ink);
    vec![
        with_hint(button_face(ButtonLegend::B), "Cancel", hint, true),
        with_hint(button_face(ButtonLegend::Select), "Mode", hint, true),
        with_hint(
            button_pair(ButtonLegend::Left, ButtonLegend::Right),
            "Swap",
            hint,
            false,
        ),
        with_hint(button_face(ButtonLegend::A), "Link", hint, false),
        with_hint(button_face(ButtonLegend::A), "OK", hint, false),
        with_hint(button_face(ButtonLegend::B), "Back", hint, true),
        with_hint(button_face(ButtonLegend::A), "End Link", hint, false),
    ]
}

/// `hint_on_right` puts the word after the button, for a legend parked on the left of the footer.
fn with_hint(button: UndoFace, label: &str, ink: Option<[u8; 3]>, hint_on_right: bool) -> UndoFace {
    let word = match ink {
        Some(ink) => word_ink(label, ink),
        None => word_face(label),
    };
    let w = button.w + CAP_GAP + word.w + HINT_EDGE;
    let h = button.h;
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let text_y = h.saturating_sub(word.h) / 2;
    let (button_x, text_x) = match hint_on_right {
        true => (0, button.w + CAP_GAP),
        false => (word.w + CAP_GAP, 0),
    };
    blit(&mut rgba, w, &button.rgba, button.w, button.h, button_x, 0);
    blit(&mut rgba, w, &word.rgba, word.w, word.h, text_x, text_y);
    UndoFace { rgba, w, h }
}

pub(crate) fn button_face(which: ButtonLegend) -> UndoFace {
    let (rgba, w, h) = button_legend(which);
    UndoFace {
        rgba: rgba.to_vec(),
        w,
        h,
    }
}

pub(crate) fn button_pair(left: ButtonLegend, right: ButtonLegend) -> UndoFace {
    let (a, aw, ah) = button_legend(left);
    let (b, bw, bh) = button_legend(right);
    let (w, h) = (aw + bw, ah.max(bh));
    let mut rgba = vec![0u8; (w * h * 4) as usize];
    blit(&mut rgba, w, a, aw, ah, 0, 0);
    blit(&mut rgba, w, b, bw, bh, aw, 0);
    UndoFace { rgba, w, h }
}

pub struct QuickMenuFaces {
    pub labels: Vec<[(TexId, u32, u32); 2]>,
    pub pointer: (TexId, u32, u32),
    pub values: Vec<[(TexId, u32, u32); 2]>,
    pub carets: [(TexId, u32, u32); 2],
    pub legend: [(TexId, u32); 7],
    pub legend_light: [(TexId, u32); 7],
}

pub struct QuickMenu<'a> {
    pub row: QuickRow,
    pub hidden: &'a [QuickRow],
    pub values: [Option<QuickValue>; QuickRow::COUNT],
    pub clock: Option<[(TexId, u32, u32); 2]>,
    pub wallpaper: Option<[(TexId, u32, u32); 2]>,
    /// The slot's look, by name.
    pub theme: Option<[(TexId, u32, u32); 2]>,
    pub boot_logo: Option<[(TexId, u32, u32); 2]>,
    pub hostname: Option<[(TexId, u32, u32); 2]>,
    pub faces: Option<&'a QuickMenuFaces>,
    pub ground: Option<TexId>,
    pub palette: Option<[(TexId, u32, u32); 2]>,
    /// Each platform's bezel name, for its page under Screen.
    pub bezels: [Option<[(TexId, u32, u32); 2]>; Platform::COUNT],
    pub bezel: Option<[(TexId, u32, u32); 2]>,
    /// Each platform's shader file name, for its page under Screen, while it has one.
    pub shaders: [Option<[(TexId, u32, u32); 2]>; Platform::COUNT],
    pub shader: Option<[(TexId, u32, u32); 2]>,
    pub over_game: bool,
    /// The carousel footer carries the legends, so the centred pair is not drawn.
    pub footer_legends: bool,
    /// Where the sliding footer starts. The scrim stops there so it does not darken the strip.
    pub footer_top: f32,
    pub canvas: Canvas,
}

impl QuickMenu<'_> {
    pub fn draw(&self, out: &mut Vec<Draw>) {
        match (self.over_game, self.row.page() == QuickRow::PLAY_SCREEN) {
            (false, _) => draw_menu_ground(self.canvas, self.ground, out),
            (true, panel) => {
                let y = match panel {
                    true => {
                        let top = quick_row_top(self.row.page()[0], self.hidden);
                        top + self.canvas.extra() / 2.0 - PANEL_GAP
                    }
                    false => 0.0,
                };
                let bottom = self.footer_top.max(y);
                out.push(Draw::Rect {
                    x: 0.0,
                    y,
                    w: self.canvas.w,
                    h: bottom - y,
                    colour: [0.0, 0.0, 0.0, GROUND_SCRIM],
                });
            }
        }
        let Some(faces) = self.faces else {
            return;
        };
        let (right, pad) = (self.canvas.w - QUICK_EDGE, MENU_PAD as f32);
        let main_w = self
            .row
            .page()
            .iter()
            .filter_map(|r| faces.labels.get(r.index()))
            .map(|l| l[1].1)
            .max()
            .unwrap_or(0);
        for row in self.row.shown(self.hidden) {
            if !in_view(row, self.row, self.hidden) {
                continue;
            }
            let top = quick_row_top_at(row, self.row, self.hidden) + self.canvas.extra() / 2.0;
            let y = top + TYPE_DROP;
            let lit = row == self.row;
            if let Some(&(tex, w, h)) = faces.labels.get(row.index()).map(|l| &l[lit as usize]) {
                let x = match row.centred() {
                    true => self.canvas.centred(main_w as f32),
                    false => QUICK_LABEL_X - pad,
                };
                push(out, tex, x, y, w, h);
                if lit {
                    let (tex, pw, ph) = faces.pointer;
                    let px = x + pad - POINTER_GAP - pw as f32;
                    push(out, tex, px, y - POINTER_BLEED as f32, pw, ph);
                }
            }
            let value = match row {
                QuickRow::DateTime => self.clock.map(|c| c[lit as usize]),
                QuickRow::Wallpaper => self.wallpaper.map(|c| c[lit as usize]),
                QuickRow::Theme => self.theme.map(|c| c[lit as usize]),
                QuickRow::BootLogo => self.boot_logo.map(|c| c[lit as usize]),
                QuickRow::Hostname => self.hostname.map(|c| c[lit as usize]),
                QuickRow::Palette => self.palette.map(|c| c[lit as usize]),
                QuickRow::BezelOf(p) => self.bezels[p.index()].map(|c| c[lit as usize]),
                QuickRow::Bezel => self.bezel.map(|c| c[lit as usize]),
                QuickRow::ShaderOf(p) if self.shaders[p.index()].is_some() => {
                    self.shaders[p.index()].map(|c| c[lit as usize])
                }
                QuickRow::Shader if self.shader.is_some() => self.shader.map(|c| c[lit as usize]),
                _ => self.values[row.index()]
                    .and_then(|v| faces.values.get(v.index()))
                    .map(|v| v[lit as usize]),
            };
            let Some((tex, w, h)) = value else {
                continue;
            };
            if !lit || row.opens() || matches!(row, QuickRow::ScreenOf(_)) {
                push(out, tex, right + pad - w as f32, y, w, h);
                continue;
            }
            let [(left_tex, lw, lh), (right_tex, rw, rh)] = faces.carets;
            let rx = right - rw as f32;
            push(out, right_tex, rx, y, rw, rh);
            let vx = rx - CARET_GAP + pad - w as f32;
            push(out, tex, vx, y, w, h);
            push(out, left_tex, vx + pad - CARET_GAP - lw as f32, y, lw, lh);
        }
        if self.over_game || self.footer_legends {
            return;
        }
        let [back, change, open, resume, _, hide, show] = faces.legend;
        let back = match self.row.page() == QuickRow::PLAY {
            true => resume,
            false => back,
        };
        let mut hints = vec![back];
        if matches!(self.row, QuickRow::ScreenOf(_)) {
            let toggle = match self.values[self.row.index()] {
                Some(QuickValue::Hide) => show,
                _ => hide,
            };
            hints.push(toggle);
            if self.row.opens() {
                hints.push(open);
            }
        } else {
            hints.push(if self.row.opens() { open } else { change });
        }
        for (tex, w, x) in centred_hints(self.canvas, &hints, LEGEND_GAP) {
            push(out, tex, x, LEGEND_Y + self.canvas.extra(), w, HINT_H);
        }
    }
}

pub fn draw_menu_ground(canvas: Canvas, ground: Option<TexId>, out: &mut Vec<Draw>) {
    let (w, h) = (canvas.w, canvas.h);
    match ground {
        Some(tex) => {
            out.push(Draw::Part {
                x: 0.0,
                y: 0.0,
                w,
                h,
                tex,
                alpha: 1.0,
                uv: canvas.cover(OUT_W as f32),
            });
            out.push(Draw::Rect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                colour: [0.0, 0.0, 0.0, GROUND_SCRIM],
            });
        }
        None => out.push(Draw::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
            colour: opening(),
        }),
    }
}

/// The most rows a page shows at once. A longer page scrolls to keep the chosen row in view.
pub const QUICK_ROWS_MAX: usize = 7;

/// Where `row` sits on its page while it is the chosen one.
pub fn quick_row_top(row: QuickRow, hidden: &[QuickRow]) -> f32 {
    quick_row_top_at(row, row, hidden)
}

/// Where `row` sits on its page while `chosen` is the row picked on it. On a page longer than
/// `QUICK_ROWS_MAX`, a row scrolled out of view sits off the window, above or below it.
pub fn quick_row_top_at(row: QuickRow, chosen: QuickRow, hidden: &[QuickRow]) -> f32 {
    let len = row.shown(hidden).len();
    let first = window_first(len, chosen.position(hidden));
    let rows = QUICK_PITCH * len.min(QUICK_ROWS_MAX) as f32;
    let top = match row.page() == QuickRow::PLAY_SCREEN {
        true => OUT_H as f32 - MOUTH_H - PANEL_GAP - rows,
        false => (LEGEND_Y - rows) / 2.0,
    };
    top + QUICK_PITCH * (row.position(hidden) as f32 - first as f32)
}

/// The first row in view on a page of `len` rows with the one at `chosen` picked: the window
/// keeps the chosen row as near its middle as the page's ends allow.
fn window_first(len: usize, chosen: usize) -> usize {
    if len <= QUICK_ROWS_MAX {
        return 0;
    }
    chosen
        .saturating_sub(QUICK_ROWS_MAX / 2)
        .min(len - QUICK_ROWS_MAX)
}

/// Whether `row` is in the window while `chosen` is picked.
fn in_view(row: QuickRow, chosen: QuickRow, hidden: &[QuickRow]) -> bool {
    let len = row.shown(hidden).len();
    let first = window_first(len, chosen.position(hidden));
    (first..first + QUICK_ROWS_MAX).contains(&row.position(hidden))
}

fn push(out: &mut Vec<Draw>, tex: TexId, x: f32, y: f32, w: u32, h: u32) {
    out.push(Draw::Tex {
        x: x.round(),
        y: y.round(),
        w: w as f32,
        h: h as f32,
        tex,
        alpha: 1.0,
    });
}
