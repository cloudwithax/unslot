use std::path::{Path, PathBuf};

use crate::atomic::atomic_write;
use crate::gb_palette::GbPalette;
use crate::platform::Platform;

/// The backlight's lowest step that is lit: step 0 is the screen off, which only a closed lid asks for.
pub const BRIGHTNESS_MIN: u8 = 1;
pub const BRIGHTNESS_MAX: u8 = 9;
pub const BLUE_LIGHT_MAX: u8 = 9;
/// Software dim steps below the backlight's lowest level.
pub const DIM_MAX: u8 = 6;
pub const SATURATION_MAX: u8 = 9;
pub const CONTRAST_MAX: u8 = 9;
pub const VOLUME_MAX: u8 = 100;

pub const UTC_OFFSET_MIN: i16 = -720;
pub const UTC_OFFSET_MAX: i16 = 840;

/// Fast-forward speeds in quarters of a frame a present: off, 1.5x, 2x, 3x, 4x and 6x.
pub const FF_SPEEDS: [u8; 6] = [0, 6, 8, 12, 16, 24];

/// How each speed is written, as the multiple, so a card from before 1.5x still reads.
const FF_SPEED_TEXT: [&str; 6] = ["0", "1.5", "2", "3", "4", "6"];

pub const FF_SPEED_DEFAULT: u8 = 24;

pub const RUN_AHEAD_MAX: u8 = 1;

pub const RECENTS_MAX: usize = 10;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Recent {
    pub platform: Platform,
    pub stem: String,
}

/// The slot's look: the plain dark or light one, a Game Boy Advance SP's shell colour, or a set
/// of your own from a folder under `Slots` on the card.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Appearance {
    #[default]
    Dark,
    Light,
    Sp(SpColour),
    Own(String),
}

/// The SP shell colours unslot draws its slot in.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum SpColour {
    Graphite,
    Platinum,
    PearlPink,
    PearlBlue,
    PearlBlueDark,
}

impl SpColour {
    pub const ALL: [SpColour; 5] = [
        SpColour::Graphite,
        SpColour::Platinum,
        SpColour::PearlPink,
        SpColour::PearlBlue,
        SpColour::PearlBlueDark,
    ];

    pub fn name(self) -> &'static str {
        match self {
            SpColour::Graphite => "graphite",
            SpColour::Platinum => "platinum",
            SpColour::PearlPink => "pearl-pink",
            SpColour::PearlBlue => "pearl-blue",
            SpColour::PearlBlueDark => "pearl-blue-dark",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            SpColour::Graphite => "Graphite",
            SpColour::Platinum => "Platinum",
            SpColour::PearlPink => "Pearl Pink",
            SpColour::PearlBlue => "Pearl Blue",
            SpColour::PearlBlueDark => "Pearl Blue Dark",
        }
    }

    /// Whether the shell is pale enough that the footer is printed on it in black.
    pub fn light(self) -> bool {
        !matches!(self, SpColour::Graphite | SpColour::PearlBlueDark)
    }
}

impl Appearance {
    /// Whether the footer is printed in black. A set of your own is judged from its picture,
    /// which the store never sees, so it is taken as dark here.
    pub fn light(&self) -> bool {
        match self {
            Appearance::Dark | Appearance::Own(_) => false,
            Appearance::Light => true,
            Appearance::Sp(c) => c.light(),
        }
    }

    pub fn name(&self) -> String {
        match self {
            Appearance::Dark => "dark".into(),
            Appearance::Light => "light".into(),
            Appearance::Sp(c) => c.name().into(),
            Appearance::Own(name) => format!("own:{name}"),
        }
    }

    pub fn label(&self) -> String {
        match self {
            Appearance::Dark => "Dark".into(),
            Appearance::Light => "Light".into(),
            Appearance::Sp(c) => c.label().into(),
            Appearance::Own(name) => name.clone(),
        }
    }

    pub fn parse(name: &str) -> Option<Appearance> {
        match name {
            "dark" => Some(Appearance::Dark),
            "light" => Some(Appearance::Light),
            _ => match name.strip_prefix("own:") {
                Some(own) if !own.is_empty() => Some(Appearance::Own(own.into())),
                Some(_) => None,
                None => SpColour::ALL
                    .into_iter()
                    .find(|c| c.name() == name)
                    .map(Appearance::Sp),
            },
        }
    }

    /// Every look there is to pick, in the Theme row's order, with `own` the sets on the card.
    pub fn choices(own: &[String]) -> Vec<Appearance> {
        let mut all = vec![Appearance::Dark, Appearance::Light];
        all.extend(SpColour::ALL.map(Appearance::Sp));
        all.extend(own.iter().cloned().map(Appearance::Own));
        all
    }

    /// The look beside this one among `choices`, wrapping at the ends.
    pub fn step(&self, choices: &[Appearance], right: bool) -> Appearance {
        let n = choices.len();
        let at = choices.iter().position(|c| c == self).unwrap_or(0);
        choices[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
        .clone()
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum WallpaperTint {
    #[default]
    Off,
    Low,
    Medium,
    High,
}

impl WallpaperTint {
    pub const ALL: [WallpaperTint; 4] = [
        WallpaperTint::Off,
        WallpaperTint::Low,
        WallpaperTint::Medium,
        WallpaperTint::High,
    ];

    pub fn key(self) -> &'static str {
        match self {
            WallpaperTint::Off => "off",
            WallpaperTint::Low => "low",
            WallpaperTint::Medium => "medium",
            WallpaperTint::High => "high",
        }
    }

    pub fn parse(value: &str) -> Option<WallpaperTint> {
        WallpaperTint::ALL.into_iter().find(|t| t.key() == value)
    }

    pub fn step(self, right: bool) -> WallpaperTint {
        let n = WallpaperTint::ALL.len();
        let at = WallpaperTint::ALL
            .iter()
            .position(|t| *t == self)
            .unwrap_or(0);
        let next = if right { at + 1 } else { at + n - 1 };
        WallpaperTint::ALL[next % n]
    }
}

/// What the battery in the corners shows: its icon, its percentage, or both.
/// Analog stick / RGB ring lighting effect.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum StickLedMode {
    Off,
    #[default]
    Rainbow,
    Cycle,
    Solid,
    Breath,
    Pulse,
    Reactive,
    CustomCycle,
}

impl StickLedMode {
    pub const ALL: [StickLedMode; 8] = [
        StickLedMode::Off,
        StickLedMode::Rainbow,
        StickLedMode::Cycle,
        StickLedMode::Solid,
        StickLedMode::Breath,
        StickLedMode::Pulse,
        StickLedMode::Reactive,
        StickLedMode::CustomCycle,
    ];

    pub fn key(self) -> &'static str {
        match self {
            StickLedMode::Off => "off",
            StickLedMode::Rainbow => "rainbow",
            StickLedMode::Cycle => "cycle",
            StickLedMode::Solid => "solid",
            StickLedMode::Breath => "breath",
            StickLedMode::Pulse => "pulse",
            StickLedMode::Reactive => "reactive",
            StickLedMode::CustomCycle => "custom_cycle",
        }
    }

    pub fn parse(value: &str) -> Option<StickLedMode> {
        match value.trim() {
            "0" | "off" => Some(StickLedMode::Off),
            "1" | "rainbow" => Some(StickLedMode::Rainbow),
            "cycle" => Some(StickLedMode::Cycle),
            "solid" => Some(StickLedMode::Solid),
            "breath" => Some(StickLedMode::Breath),
            "pulse" => Some(StickLedMode::Pulse),
            "reactive" => Some(StickLedMode::Reactive),
            "custom_cycle" => Some(StickLedMode::CustomCycle),
            _ => None,
        }
    }

    pub fn uses_color(self) -> bool {
        matches!(
            self,
            StickLedMode::Solid
                | StickLedMode::Breath
                | StickLedMode::Pulse
                | StickLedMode::Reactive
        )
    }

    pub fn step(self, right: bool) -> StickLedMode {
        let n = Self::ALL.len();
        let at = Self::ALL.iter().position(|m| *m == self).unwrap_or(0);
        let next = if right { at + 1 } else { at + n - 1 };
        Self::ALL[next % n]
    }
}

/// Color for Solid / Breath / Pulse stick LED modes: curated presets or any custom `#RRGGBB`.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum StickLedColor {
    #[default]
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
    Custom([u8; 3]),
}

impl StickLedColor {
    pub const PRESETS: [StickLedColor; 11] = [
        StickLedColor::Ice,
        StickLedColor::White,
        StickLedColor::Red,
        StickLedColor::Orange,
        StickLedColor::Amber,
        StickLedColor::Green,
        StickLedColor::Cyan,
        StickLedColor::Blue,
        StickLedColor::Purple,
        StickLedColor::Magenta,
        StickLedColor::Warm,
    ];

    pub fn rgb(self) -> [u8; 3] {
        match self {
            StickLedColor::Ice => [0xb4, 0xd2, 0xff],
            StickLedColor::White => [0xff, 0xff, 0xff],
            StickLedColor::Red => [0xff, 0x28, 0x28],
            StickLedColor::Orange => [0xff, 0x78, 0x14],
            StickLedColor::Amber => [0xff, 0xb8, 0x1c],
            StickLedColor::Green => [0x22, 0xe0, 0x55],
            StickLedColor::Cyan => [0x00, 0xe5, 0xff],
            StickLedColor::Blue => [0x28, 0x78, 0xff],
            StickLedColor::Purple => [0x9b, 0x3c, 0xff],
            StickLedColor::Magenta => [0xff, 0x2e, 0xa6],
            StickLedColor::Warm => [0xff, 0xd2, 0x96],
            StickLedColor::Custom(rgb) => rgb,
        }
    }

    pub fn hex(self) -> String {
        let [r, g, b] = self.rgb();
        format!("{r:02X}{g:02X}{b:02X}")
    }

    pub fn key(self) -> String {
        match self {
            StickLedColor::Ice => "ice".into(),
            StickLedColor::White => "white".into(),
            StickLedColor::Red => "red".into(),
            StickLedColor::Orange => "orange".into(),
            StickLedColor::Amber => "amber".into(),
            StickLedColor::Green => "green".into(),
            StickLedColor::Cyan => "cyan".into(),
            StickLedColor::Blue => "blue".into(),
            StickLedColor::Purple => "purple".into(),
            StickLedColor::Magenta => "magenta".into(),
            StickLedColor::Warm => "warm".into(),
            StickLedColor::Custom([r, g, b]) => format!("#{r:02X}{g:02X}{b:02X}"),
        }
    }

    pub fn parse_hex(s: &str) -> Option<[u8; 3]> {
        let hex = s.trim().strip_prefix('#').unwrap_or(s.trim());
        if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some([r, g, b])
    }

    pub fn parse(value: &str) -> Option<StickLedColor> {
        let v = value.trim();
        if let Some(hit) = Self::PRESETS
            .into_iter()
            .find(|c| c.key().eq_ignore_ascii_case(v))
        {
            return Some(hit);
        }
        Self::parse_hex(v).map(StickLedColor::Custom)
    }

    pub fn step(self, right: bool) -> StickLedColor {
        let n = Self::PRESETS.len();
        let at = Self::PRESETS.iter().position(|c| *c == self);
        match at {
            Some(i) => {
                let next = if right { i + 1 } else { i + n - 1 };
                Self::PRESETS[next % n]
            }
            None => {
                if right {
                    Self::PRESETS[0]
                } else {
                    Self::PRESETS[n - 1]
                }
            }
        }
    }
}

/// Default color stops for `StickLedMode::CustomCycle`.
pub fn default_stick_led_sequence() -> Vec<[u8; 3]> {
    vec![
        StickLedColor::Cyan.rgb(),
        StickLedColor::Purple.rgb(),
        StickLedColor::Magenta.rgb(),
        StickLedColor::Amber.rgb(),
    ]
}

#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum BatteryDisplay {
    #[default]
    Both,
    Icon,
    Percent,
}

impl BatteryDisplay {
    pub const ALL: [BatteryDisplay; 3] = [
        BatteryDisplay::Both,
        BatteryDisplay::Icon,
        BatteryDisplay::Percent,
    ];

    pub fn key(self) -> &'static str {
        match self {
            BatteryDisplay::Both => "both",
            BatteryDisplay::Icon => "icon",
            BatteryDisplay::Percent => "percent",
        }
    }

    pub fn parse(value: &str) -> Option<BatteryDisplay> {
        BatteryDisplay::ALL.into_iter().find(|d| d.key() == value)
    }

    pub fn icon(self) -> bool {
        self != BatteryDisplay::Percent
    }

    pub fn percent(self) -> bool {
        self != BatteryDisplay::Icon
    }

    pub fn step(self, right: bool) -> BatteryDisplay {
        let n = BatteryDisplay::ALL.len();
        let at = BatteryDisplay::ALL
            .iter()
            .position(|d| *d == self)
            .unwrap_or(0);
        let next = if right { at + 1 } else { at + n - 1 };
        BatteryDisplay::ALL[next % n]
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum WallpaperPick {
    None,
    Random,
    #[default]
    Default,
    Blur,
    File(String),
}

impl WallpaperPick {
    pub fn key(&self) -> String {
        match self {
            WallpaperPick::None => "none".to_string(),
            WallpaperPick::Random => "random".to_string(),
            WallpaperPick::Default => "default".to_string(),
            WallpaperPick::Blur => "default_blur".to_string(),
            WallpaperPick::File(name) => name.clone(),
        }
    }

    pub fn label(&self) -> String {
        match self {
            WallpaperPick::None => "None".to_string(),
            WallpaperPick::Random => "Random".to_string(),
            WallpaperPick::Default => "Default".to_string(),
            WallpaperPick::Blur => "DEFAULT BLUR".to_string(),
            WallpaperPick::File(name) => name
                .rsplit_once('.')
                .map(|(stem, _)| stem)
                .unwrap_or(name)
                .to_string(),
        }
    }

    pub fn parse(value: &str) -> WallpaperPick {
        match value {
            "none" => WallpaperPick::None,
            "random" => WallpaperPick::Random,
            "" | "default" => WallpaperPick::Default,
            "default_blur" => WallpaperPick::Blur,
            other => WallpaperPick::File(other.to_string()),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum BezelPick {
    None,
    /// Nothing picked: the platform's own built-in frame where a 4:3 panel has one for it, else none.
    #[default]
    Auto,
    Default,
    Ags102,
    File(String),
}

impl BezelPick {
    pub fn key(&self) -> String {
        match self {
            BezelPick::None => "none".to_string(),
            BezelPick::Auto => "auto".to_string(),
            BezelPick::Default => "default".to_string(),
            BezelPick::Ags102 => "sp-frame".to_string(),
            BezelPick::File(name) => name.clone(),
        }
    }

    pub fn label(&self) -> String {
        match self {
            BezelPick::None => "None".to_string(),
            BezelPick::Auto | BezelPick::Default => "Default".to_string(),
            BezelPick::Ags102 => "AGS-102".to_string(),
            BezelPick::File(name) => {
                let stem = name
                    .rsplit_once('.')
                    .map_or(name.as_str(), |(stem, _)| stem);
                match bezel_scale(name) {
                    Some(scale) => stem[..stem.len() - scale.bezel_suffix().len()].to_string(),
                    None => stem.to_string(),
                }
            }
        }
    }

    pub fn parse(value: &str) -> BezelPick {
        match value {
            "none" => BezelPick::None,
            "default" => BezelPick::Default,
            // `ags-102` is what every card saved while the frame was the default for all of
            // them, so it says nothing about a choice: the frame is off until it is picked again.
            "" | "auto" | "ags-102" => BezelPick::Auto,
            "sp-frame" => BezelPick::Ags102,
            other => BezelPick::File(other.to_string()),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Scale {
    #[default]
    SpFrame,
    Integer,
    Fit,
    FullScreen,
}

pub fn bezel_scale(name: &str) -> Option<Scale> {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let stem = stem.to_ascii_lowercase();
    [Scale::SpFrame, Scale::Integer, Scale::Fit]
        .into_iter()
        .find(|scale| stem.ends_with(scale.bezel_suffix()))
}

pub fn bezel_for_scale(name: &str, scale: Scale) -> Option<String> {
    let from = bezel_scale(name)?;
    let (stem, ext) = name.rsplit_once('.')?;
    let base = &stem[..stem.len() - from.bezel_suffix().len()];
    Some(format!("{base}{}.{ext}", scale.bezel_suffix()))
}

impl Scale {
    pub fn bezel_suffix(self) -> &'static str {
        match self {
            Scale::SpFrame => "_spscreen",
            Scale::Integer => "_integer",
            Scale::Fit => "_fit",
            Scale::FullScreen => "_fullscreen",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Scale::SpFrame => "sp-frame",
            Scale::Integer => "integer",
            Scale::Fit => "fit",
            Scale::FullScreen => "full-screen",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Scale::SpFrame => "SP Screen",
            Scale::Integer => "Integer",
            Scale::Fit => "Fit",
            Scale::FullScreen => "Full Screen",
        }
    }

    pub fn parse(name: &str) -> Option<Scale> {
        match name {
            "sp-frame" => Some(Scale::SpFrame),
            "integer" => Some(Scale::Integer),
            "fit" => Some(Scale::Fit),
            "full-screen" => Some(Scale::FullScreen),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Stretch {
    #[default]
    Classic,
    FullScreen,
}

impl Stretch {
    pub fn name(self) -> &'static str {
        match self {
            Stretch::Classic => "classic",
            Stretch::FullScreen => "full-screen",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Stretch::Classic => "Classic",
            Stretch::FullScreen => "Full Screen",
        }
    }

    pub fn parse(name: &str) -> Option<Stretch> {
        match name {
            "classic" => Some(Stretch::Classic),
            "full-screen" => Some(Stretch::FullScreen),
            _ => None,
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SlotState {
    /// Minutes without input before sleeping; zero disables idle sleep.
    pub sleep_after: u8,
    /// Minutes asleep before powering off; zero means never.
    pub power_off_after: u8,
    /// `unslot`, `BaseOS`, or a file name in Bootlogos.
    pub boot_logo: String,
    pub cart: Option<String>,
    pub cart_platform: Option<Platform>,
    pub brightness: u8,
    pub blue_light: u8,
    /// How many software steps the picture is dimmed past the lowest backlight.
    pub dim: u8,
    pub saturation: u8,
    pub contrast: u8,
    pub volume: u8,
    pub volume_hp: u8,
    pub muted: bool,
    pub muted_hp: bool,
    pub clock_set: bool,
    pub utc_offset_min: i16,
    pub rumble: bool,
    /// Whether the D-pad moves the left stick in a game, for the models without one.
    pub dpad_stick: bool,
    /// Whether a game shows the frames a second the core is running at.
    pub show_fps: bool,
    /// Whether the downloaded cores update themselves once the Wi-Fi is up.
    pub auto_cores: bool,
    /// Whether missing labels are looked for while the lid is shut and the Wi-Fi is up.
    pub art_asleep: bool,
    /// Whether RetroAchievements runs in hardcore: no rewind and no states loaded, a game
    /// always starting from power on.
    pub hardcore: bool,
    pub ff_speed: u8,
    pub ff_sound: bool,
    /// One a platform, in `Platform::ALL` order.
    pub screens: [Screen; Platform::COUNT],
    pub eject_save: bool,
    pub turbo: bool,
    pub rewind: bool,
    pub runahead: u8,
    pub gb_palettes: bool,
    pub gb_palette: GbPalette,
    pub appearance: Appearance,
    pub wallpaper: WallpaperPick,
    pub wallpaper_tint: WallpaperTint,
    pub show_recents: bool,
    pub show_titles: bool,
    /// Whether the games listed in `Config/hidden.txt` are on the shelves anyway.
    pub show_hidden: bool,
    pub battery_display: BatteryDisplay,
    /// Whether the clock reads 7:05 PM rather than 19:05.
    pub clock_12h: bool,
    /// Whether the menus play their button sounds.
    pub menu_sounds: bool,
    /// Whether the menus nudge the rumble motor, apart from a game's own rumble.
    pub haptics: bool,
    pub stick_led: StickLedMode,
    pub stick_led_color: StickLedColor,
    /// Color stops for `StickLedMode::CustomCycle` (2..=8 RGB stops).
    pub stick_led_sequence: Vec<[u8; 3]>,
    /// Whether the sound goes to the TV with the picture, or stays on the speaker or headphones.
    pub tv_sound: bool,
    /// Whether the left stick presses the d-pad, on a handheld that has one.
    pub left_stick_dpad: bool,
    /// Whether the Wi-Fi is meant to be on, so it comes back on at boot.
    pub wifi: bool,
    /// Whether Bluetooth is meant to be on, likewise.
    pub bluetooth: bool,
    /// Whether BaseOS's SSH server is left running. It starts at boot whatever slot says.
    pub ssh: bool,
    /// Whether the card is shared over SMB.
    pub samba: bool,
    /// Whether Syncthing runs, with its settings in `Config/syncthing` on the card.
    pub syncthing: bool,
    pub tailscale: bool,
    /// The WireGuard tunnel to bring up, by the name of its config in `Config/wireguard`.
    pub vpn: Option<String>,
    /// The root password slot sets for SSH and file sharing, or None to keep BaseOS's own. Kept
    /// as written, as BaseOS keeps its own in baseos.conf.
    pub password: Option<String>,
    pub recents: Vec<Recent>,
    pub favorites: Vec<Recent>,
    pub shelf: Option<String>,
    pub shelf_cart: Option<Recent>,
    pub scale_gba: Scale,
    pub scale_gb: Scale,
    pub scale_gbc: Scale,
    /// Each system's Stretch: the Game Boy family's in the Game Boy canvas, the others' whether
    /// the picture keeps its own shape or fills the screen.
    pub stretches: [Stretch; Platform::COUNT],
    /// Whether each platform's shelf is hidden from the carousel.
    pub hidden_shelves: [bool; Platform::COUNT],
}

/// How each frame is blended with the ones before it, as the handhelds' slow LCDs did.
#[derive(Copy, Clone, PartialEq, Eq, Debug, Default)]
pub enum Blending {
    #[default]
    Off,
    /// Each frame averaged with the last, which is what flickering transparency was made for.
    Mix,
    /// An LCD's slow response: lit pixels rise fast and dark ones fade slowly.
    Ghosting,
}

impl Blending {
    pub const ALL: [Blending; 3] = [Blending::Off, Blending::Mix, Blending::Ghosting];

    pub fn key(self) -> &'static str {
        match self {
            Blending::Off => "off",
            Blending::Mix => "mix",
            Blending::Ghosting => "ghosting",
        }
    }

    pub fn parse(value: &str) -> Option<Blending> {
        Blending::ALL.into_iter().find(|b| b.key() == value)
    }

    pub fn step(self, right: bool) -> Blending {
        let n = Blending::ALL.len();
        let at = self as usize;
        Blending::ALL[if right {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        }]
    }
}

/// How one platform's picture is drawn.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Screen {
    pub shader: Shader,
    pub colour_correction: bool,
    pub blending: Blending,
    pub bezel: BezelPick,
    /// A RetroArch shader in `Shaders` the picture is drawn with instead of `shader`, by name.
    pub custom_shader: Option<String>,
}

impl Screen {
    pub fn default_for(platform: Platform) -> Screen {
        Screen {
            shader: platform.spec().shader,
            colour_correction: false,
            blending: Blending::Off,
            bezel: BezelPick::Auto,
            custom_shader: None,
        }
    }
}

impl SlotState {
    pub fn screen(&self, platform: Platform) -> &Screen {
        &self.screens[platform.index()]
    }

    pub fn screen_mut(&mut self, platform: Platform) -> &mut Screen {
        &mut self.screens[platform.index()]
    }

    pub fn is_shelf_hidden(&self, platform: Platform) -> bool {
        self.hidden_shelves[platform.index()]
    }

    pub fn set_shelf_hidden(&mut self, platform: Platform, hidden: bool) {
        self.hidden_shelves[platform.index()] = hidden;
    }

    pub fn played(&mut self, platform: Platform, stem: &str) {
        self.recents
            .retain(|r| !(r.platform == platform && r.stem == stem));
        self.recents.insert(
            0,
            Recent {
                platform,
                stem: stem.to_string(),
            },
        );
        self.recents.truncate(RECENTS_MAX);
    }

    pub fn is_favorite(&self, platform: Platform, stem: &str) -> bool {
        self.favorites
            .iter()
            .any(|f| f.platform == platform && f.stem == stem)
    }

    pub fn toggle_favorite(&mut self, platform: Platform, stem: &str) -> bool {
        if self.is_favorite(platform, stem) {
            self.favorites
                .retain(|f| !(f.platform == platform && f.stem == stem));
            return false;
        }
        self.favorites.push(Recent {
            platform,
            stem: stem.to_string(),
        });
        true
    }
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Shader {
    Off,
    Lcd3x,
    Grid,
    Dot,
    Simpletex,
}

impl Shader {
    pub fn name(self) -> &'static str {
        match self {
            Shader::Off => "off",
            Shader::Lcd3x => "lcd3x",
            Shader::Grid => "grid",
            Shader::Dot => "dot",
            Shader::Simpletex => "simpletex",
        }
    }

    pub fn parse(name: &str) -> Option<Shader> {
        [
            Shader::Off,
            Shader::Lcd3x,
            Shader::Grid,
            Shader::Dot,
            Shader::Simpletex,
        ]
        .into_iter()
        .find(|s| s.name() == name)
    }

    pub fn step(self, choices: &[Shader], right: bool) -> Shader {
        let n = choices.len();
        let at = choices.iter().position(|&s| s == self).unwrap_or(0);
        let next = if right { at + 1 } else { at + n - 1 };
        choices[next % n]
    }
}

impl Default for SlotState {
    fn default() -> Self {
        SlotState {
            sleep_after: 0,
            power_off_after: 3,
            boot_logo: "unslot".into(),
            cart: None,
            cart_platform: None,
            brightness: 5,
            blue_light: 0,
            dim: 0,
            saturation: 0,
            contrast: 0,
            volume: 60,
            volume_hp: 60,
            muted: false,
            muted_hp: false,
            clock_set: false,
            utc_offset_min: 0,
            rumble: true,
            dpad_stick: false,
            show_fps: false,
            auto_cores: false,
            art_asleep: false,
            hardcore: false,
            ff_speed: FF_SPEED_DEFAULT,
            ff_sound: false,
            screens: Platform::ALL.map(Screen::default_for),
            eject_save: true,
            turbo: true,
            rewind: true,
            runahead: 0,
            gb_palettes: false,
            gb_palette: GbPalette::DEFAULT,
            appearance: Appearance::Dark,
            wallpaper: WallpaperPick::Default,
            wallpaper_tint: WallpaperTint::Off,
            show_recents: false,
            clock_12h: false,
            menu_sounds: true,
            haptics: true,
            stick_led: StickLedMode::Rainbow,
            stick_led_color: StickLedColor::Ice,
            stick_led_sequence: default_stick_led_sequence(),
            tv_sound: true,
            left_stick_dpad: true,
            show_titles: false,
            show_hidden: false,
            battery_display: BatteryDisplay::Both,
            wifi: false,
            bluetooth: false,
            ssh: true,
            samba: false,
            syncthing: false,
            tailscale: false,
            vpn: None,
            password: None,
            recents: Vec::new(),
            favorites: Vec::new(),
            shelf: None,
            shelf_cart: None,
            scale_gba: Scale::default(),
            scale_gb: Scale::default(),
            scale_gbc: Scale::default(),
            stretches: [Stretch::default(); Platform::COUNT],
            hidden_shelves: [false; Platform::COUNT],
        }
    }
}

fn state_path(root: &Path) -> PathBuf {
    root.join("Config").join("slot.state")
}

const RECENTS_FILE: &str = "recents.txt";
const FAVORITES_FILE: &str = "favorites.txt";

fn list_path(root: &Path, name: &str) -> PathBuf {
    root.join("Config").join(name)
}

pub fn read_slot_state(root: &Path) -> SlotState {
    let mut s: SlotState = std::fs::read(state_path(root))
        .ok()
        .and_then(|b| String::from_utf8(b).ok())
        .and_then(|s| parse(&s))
        .unwrap_or_default();
    s.recents = read_list(root, RECENTS_FILE);
    s.recents.truncate(RECENTS_MAX);
    s.favorites = read_list(root, FAVORITES_FILE);
    s
}

fn read_list(root: &Path, name: &str) -> Vec<Recent> {
    let text = std::fs::read_to_string(list_path(root, name)).unwrap_or_default();
    let mut list: Vec<Recent> = Vec::new();
    for r in text.lines().filter_map(recent_value) {
        if !list.contains(&r) {
            list.push(r);
        }
    }
    list
}

fn write_list(root: &Path, name: &str, list: &[Recent]) -> std::io::Result<()> {
    let text: String = list
        .iter()
        .map(|r| format!("{}/{}\n", r.platform.key(), r.stem))
        .collect();
    let path = list_path(root, name);
    if std::fs::read(&path).map_or(text.is_empty(), |old| old == text.as_bytes()) {
        return Ok(());
    }
    atomic_write(&path, text.as_bytes())
}

pub fn write_slot_state(root: &Path, s: &SlotState) -> std::io::Result<()> {
    let mut text = format!(
        "cart={}\ncart_platform={}\nbrightness={}\nblue_light={}\nvolume={}\nvolume_hp={}\nmuted={}\nmuted_hp={}\nclock_set={}\nutc_offset_min={}\nrumble={}\nff_speed={}\nff_sound={}\neject_save={}\nturbo={}\nrewind={}\nrunahead={}\ngb_palettes={}\ngb_palette={}\nappearance={}\nwallpaper={}\n",
        s.cart.as_deref().unwrap_or(""),
        s.cart_platform.map_or(String::new(), Platform::key),
        s.brightness,
        s.blue_light,
        s.volume,
        s.volume_hp,
        s.muted as u8,
        s.muted_hp as u8,
        s.clock_set as u8,
        s.utc_offset_min,
        s.rumble as u8,
        ff_speed_text(s.ff_speed),
        s.ff_sound as u8,
        s.eject_save as u8,
        s.turbo as u8,
        s.rewind as u8,
        s.runahead,
        s.gb_palettes as u8,
        s.gb_palette.core_name(),
        s.appearance.name(),
        s.wallpaper.key()
    );
    text.push_str(&format!(
        "sleep_after={}\npower_off_after={}\nboot_logo={}\n",
        s.sleep_after, s.power_off_after, s.boot_logo
    ));
    for p in Platform::ALL {
        let (key, screen) = (p.key(), s.screen(p));
        text.push_str(&format!(
            "colour_correction_{key}={}\n",
            screen.colour_correction as u8
        ));
        text.push_str(&format!("shader_{key}={}\n", screen.shader.name()));
        text.push_str(&format!("bezel_{key}={}\n", screen.bezel.key()));
        text.push_str(&format!("blending_{key}={}\n", screen.blending.key()));
        text.push_str(&format!(
            "stretch_{key}={}\n",
            s.stretches[p.index()].name()
        ));
        if let Some(file) = &screen.custom_shader {
            text.push_str(&format!("shader_file_{key}={file}\n"));
        }
        if s.hidden_shelves[p.index()] {
            text.push_str(&format!("hide_shelf_{key}=1\n"));
        }
    }
    text.push_str(&format!("wallpaper_tint={}\n", s.wallpaper_tint.key()));
    text.push_str(&format!("show_recents={}\n", s.show_recents as u8));
    text.push_str(&format!("show_titles={}\n", s.show_titles as u8));
    text.push_str(&format!("show_hidden={}\n", s.show_hidden as u8));
    text.push_str(&format!("battery_display={}\n", s.battery_display.key()));
    text.push_str(&format!("clock_12h={}\n", s.clock_12h as u8));
    text.push_str(&format!("menu_sounds={}\n", s.menu_sounds as u8));
    text.push_str(&format!("haptics={}\n", s.haptics as u8));
    text.push_str(&format!("stick_led={}\n", s.stick_led.key()));
    text.push_str(&format!("stick_led_color={}\n", s.stick_led_color.key()));
    if !s.stick_led_sequence.is_empty() {
        let seq: Vec<String> = s
            .stick_led_sequence
            .iter()
            .map(|[r, g, b]| format!("{r:02X}{g:02X}{b:02X}"))
            .collect();
        text.push_str(&format!("stick_led_sequence={}\n", seq.join(",")));
    }
    text.push_str(&format!("dpad_stick={}\n", s.dpad_stick as u8));
    text.push_str(&format!("show_fps={}\n", s.show_fps as u8));
    text.push_str(&format!("auto_cores={}\n", s.auto_cores as u8));
    text.push_str(&format!("art_asleep={}\n", s.art_asleep as u8));
    text.push_str(&format!("hardcore={}\n", s.hardcore as u8));
    text.push_str(&format!("tv_sound={}\n", s.tv_sound as u8));
    text.push_str(&format!("left_stick_dpad={}\n", s.left_stick_dpad as u8));
    text.push_str(&format!("dim={}\n", s.dim));
    text.push_str(&format!("saturation={}\n", s.saturation));
    text.push_str(&format!("contrast={}\n", s.contrast));
    text.push_str(&format!("wifi={}\n", s.wifi as u8));
    text.push_str(&format!("bluetooth={}\n", s.bluetooth as u8));
    text.push_str(&format!("ssh={}\n", s.ssh as u8));
    text.push_str(&format!("samba={}\n", s.samba as u8));
    text.push_str(&format!("syncthing={}\n", s.syncthing as u8));
    text.push_str(&format!("tailscale={}\n", s.tailscale as u8));
    text.push_str(&format!("vpn={}\n", s.vpn.as_deref().unwrap_or("")));
    text.push_str(&format!(
        "password={}\n",
        s.password.as_deref().unwrap_or("")
    ));
    text.push_str(&format!("shelf={}\n", s.shelf.as_deref().unwrap_or("")));
    text.push_str(&format!(
        "shelf_cart={}\n",
        s.shelf_cart.as_ref().map_or(String::new(), |r| format!(
            "{}/{}",
            r.platform.key(),
            r.stem
        ))
    ));
    text.push_str(&format!(
        "scale_gba={}\nscale_gb={}\nscale_gbc={}\n",
        s.scale_gba.name(),
        s.scale_gb.name(),
        s.scale_gbc.name(),
    ));
    atomic_write(&state_path(root), text.as_bytes())?;
    write_list(root, RECENTS_FILE, &s.recents)?;
    write_list(root, FAVORITES_FILE, &s.favorites)
}

fn parse(text: &str) -> Option<SlotState> {
    let mut sleep_after = 0;
    let mut power_off_after = 3;
    let mut boot_logo = "unslot".to_string();
    let mut cart = None;
    let mut cart_platform = None;
    let mut brightness = None;
    let mut blue_light = None;
    let mut volume = None;
    let mut volume_hp = None;
    let mut muted = None;
    let mut muted_hp = None;
    let mut clock_set = None;
    let mut utc_offset_min = None;
    let mut rumble = None;
    let mut ff_speed = None;
    let mut ff_sound = None;
    let mut colour_correction = None;
    let mut colour_corrections: [Option<bool>; Platform::COUNT] = [None; Platform::COUNT];
    let mut shaders: [Option<Shader>; Platform::COUNT] = [None; Platform::COUNT];
    let mut bezels: [Option<BezelPick>; Platform::COUNT] = std::array::from_fn(|_| None);
    let mut blendings: [Option<Blending>; Platform::COUNT] = [None; Platform::COUNT];
    let mut custom_shaders: [Option<String>; Platform::COUNT] = std::array::from_fn(|_| None);
    let mut eject_save = None;
    let mut turbo = None;
    let mut rewind = None;
    let mut runahead = None;
    let mut gb_palettes = None;
    let mut gb_palette = None;
    let mut appearance = None;
    let mut wallpaper = None;
    let mut wallpaper_tint = None;
    let mut show_recents = None;
    let mut clock_12h = None;
    let mut menu_sounds = None;
    let mut haptics = None;
    let mut stick_led = None;
    let mut stick_led_color = None;
    let mut stick_led_sequence = None;
    let mut dpad_stick = None;
    let mut show_fps = None;
    let mut auto_cores = None;
    let mut art_asleep = None;
    let mut hardcore = None;
    let mut tv_sound = None;
    let mut left_stick_dpad = None;
    let mut dim = None;
    let mut saturation = None;
    let mut contrast = None;
    let mut show_titles = None;
    let mut show_hidden = None;
    let mut battery_display = None;
    let mut wifi = None;
    let mut bluetooth = None;
    let mut ssh = None;
    let mut samba = None;
    let mut syncthing = None;
    let mut tailscale = None;
    let mut vpn = None;
    let mut password = None;
    let mut shelf = None;
    let mut shelf_cart = None;
    let mut scale_gba = None;
    let mut scale_gb = None;
    let mut scale_gbc = None;
    let mut stretches: [Option<Stretch>; Platform::COUNT] = [None; Platform::COUNT];
    let mut hidden_shelves: [Option<bool>; Platform::COUNT] = [None; Platform::COUNT];
    for line in text.lines().filter(|l| !l.is_empty()) {
        let (key, value) = match line.split_once('=') {
            Some(kv) => kv,
            None => continue,
        };
        if let Some((setting, p)) = per_platform(key) {
            match setting {
                "colour_correction" => colour_corrections[p.index()] = flag(value),
                "blending" => blendings[p.index()] = Blending::parse(value),
                "shader" => {
                    shaders[p.index()] =
                        Shader::parse(value).filter(|s| p.spec().shaders.contains(s))
                }
                "shader_file" => {
                    custom_shaders[p.index()] = Some(value.to_string()).filter(|v| !v.is_empty())
                }
                "stretch" => stretches[p.index()] = Stretch::parse(value),
                "hide_shelf" => hidden_shelves[p.index()] = flag(value),
                _ => bezels[p.index()] = Some(BezelPick::parse(value)),
            }
            continue;
        }
        match key {
            "sleep_after" => {
                sleep_after = value
                    .parse()
                    .ok()
                    .filter(|n| [0, 1, 3, 5, 10].contains(n))
                    .unwrap_or(0);
            }
            "power_off_after" => {
                power_off_after = value
                    .parse()
                    .ok()
                    .filter(|n| [0, 1, 3, 5, 10, 30].contains(n))
                    .unwrap_or(3);
            }
            "boot_logo" => boot_logo = value.to_string(),
            "cart" => cart = Some(value.to_string()),
            "cart_platform" => cart_platform = Platform::from_key(value),
            "brightness" => brightness = Some(level(value, BRIGHTNESS_MAX)?.max(BRIGHTNESS_MIN)),
            "blue_light" => blue_light = Some(level(value, BLUE_LIGHT_MAX)?),
            "volume" => volume = Some(level(value, VOLUME_MAX)?),
            "volume_hp" => volume_hp = Some(level(value, VOLUME_MAX)?),
            "muted" => muted = Some(level(value, 1)? == 1),
            "muted_hp" => muted_hp = Some(level(value, 1)? == 1),
            "clock_set" => clock_set = Some(level(value, 1)? == 1),
            "utc_offset_min" => utc_offset_min = Some(offset(value)?),
            "rumble" => rumble = flag(value),
            "ff_speed" => ff_speed = ff_speed_value(value),
            "ff_sound" => ff_sound = flag(value),
            "colour_correction" => colour_correction = flag(value),
            "eject_save" => eject_save = flag(value),
            "turbo" => turbo = flag(value),
            "rewind" => rewind = flag(value),
            "runahead" => runahead = level(value, RUN_AHEAD_MAX),
            "gb_palettes" => gb_palettes = flag(value),
            "gb_palette" => gb_palette = GbPalette::parse(value),
            "appearance" => appearance = Appearance::parse(value),
            "wallpaper" => wallpaper = Some(WallpaperPick::parse(value)),
            "wallpaper_tint" => wallpaper_tint = WallpaperTint::parse(value),
            "show_recents" => show_recents = flag(value),
            "clock_12h" => clock_12h = flag(value),
            "menu_sounds" => menu_sounds = flag(value),
            "haptics" => haptics = flag(value),
            "stick_led" => stick_led = StickLedMode::parse(value),
            "stick_led_color" => stick_led_color = StickLedColor::parse(value),
            "stick_led_sequence" => {
                let stops: Vec<[u8; 3]> = value
                    .split(',')
                    .filter_map(StickLedColor::parse_hex)
                    .take(8)
                    .collect();
                if stops.len() >= 2 {
                    stick_led_sequence = Some(stops);
                }
            }
            "dpad_stick" => dpad_stick = flag(value),
            "show_fps" => show_fps = flag(value),
            "auto_cores" => auto_cores = flag(value),
            "art_asleep" => art_asleep = flag(value),
            "hardcore" => hardcore = flag(value),
            "tv_sound" => tv_sound = flag(value),
            "left_stick_dpad" => left_stick_dpad = flag(value),
            "dim" => dim = level(value, DIM_MAX),
            "saturation" => saturation = level(value, SATURATION_MAX),
            "contrast" => contrast = level(value, CONTRAST_MAX),
            "show_titles" => show_titles = flag(value),
            "show_hidden" => show_hidden = flag(value),
            "battery_display" => battery_display = BatteryDisplay::parse(value),
            "wifi" => wifi = flag(value),
            "bluetooth" => bluetooth = flag(value),
            "ssh" => ssh = flag(value),
            "samba" => samba = flag(value),
            "syncthing" => syncthing = flag(value),
            "tailscale" => tailscale = flag(value),
            "vpn" => vpn = Some(value.to_string()).filter(|v| !v.is_empty()),
            "password" => password = Some(value.to_string()).filter(|v| !v.is_empty()),
            "shelf" => shelf = Some(value.to_string()).filter(|v| !v.is_empty()),
            "shelf_cart" => shelf_cart = recent_value(value),
            "scale_gba" => scale_gba = Scale::parse(value),
            "scale_gb" => scale_gb = Scale::parse(value),
            "scale_gbc" => scale_gbc = Scale::parse(value),
            _ => {}
        }
    }
    let cart = cart?;
    let fallback = SlotState::default();
    let screens = Platform::ALL.map(|p| {
        let at = p.index();
        let parent = settings_parent(p).map(Platform::index);
        let own = Screen::default_for(p);
        Screen {
            colour_correction: colour_corrections[at]
                .or_else(|| parent.and_then(|q| colour_corrections[q]))
                .or(colour_correction)
                .unwrap_or(own.colour_correction),
            shader: shaders[at]
                .or_else(|| parent.and_then(|q| shaders[q]))
                .filter(|s| p.spec().shaders.contains(s))
                .unwrap_or(own.shader),
            blending: blendings[at].unwrap_or(own.blending),
            bezel: bezels[at].clone().unwrap_or(own.bezel),
            custom_shader: custom_shaders[at].take(),
        }
    });
    Some(SlotState {
        sleep_after,
        power_off_after,
        boot_logo,
        cart: if cart.is_empty() { None } else { Some(cart) },
        cart_platform,
        brightness: brightness?,
        blue_light: blue_light?,
        volume: volume?,
        volume_hp: volume_hp.or(volume)?,
        muted: muted?,
        muted_hp: muted_hp.or(muted)?,
        clock_set: clock_set?,
        utc_offset_min: utc_offset_min?,
        rumble: rumble.unwrap_or(fallback.rumble),
        dpad_stick: dpad_stick.unwrap_or(fallback.dpad_stick),
        show_fps: show_fps.unwrap_or(fallback.show_fps),
        auto_cores: auto_cores.unwrap_or(fallback.auto_cores),
        art_asleep: art_asleep.unwrap_or(fallback.art_asleep),
        hardcore: hardcore.unwrap_or(fallback.hardcore),
        ff_speed: ff_speed.unwrap_or(fallback.ff_speed),
        ff_sound: ff_sound.unwrap_or(fallback.ff_sound),
        screens,
        eject_save: eject_save.unwrap_or(fallback.eject_save),
        turbo: turbo.unwrap_or(fallback.turbo),
        rewind: rewind.unwrap_or(fallback.rewind),
        runahead: runahead.unwrap_or(fallback.runahead),
        gb_palettes: gb_palettes.unwrap_or(fallback.gb_palettes),
        gb_palette: gb_palette.unwrap_or(fallback.gb_palette),
        appearance: appearance.unwrap_or(fallback.appearance),
        wallpaper: wallpaper.unwrap_or(fallback.wallpaper),
        wallpaper_tint: wallpaper_tint.unwrap_or(fallback.wallpaper_tint),
        show_recents: show_recents.unwrap_or(fallback.show_recents),
        clock_12h: clock_12h.unwrap_or(fallback.clock_12h),
        menu_sounds: menu_sounds.unwrap_or(fallback.menu_sounds),
        haptics: haptics.unwrap_or(fallback.haptics),
        stick_led: stick_led.unwrap_or(fallback.stick_led),
        stick_led_color: stick_led_color.unwrap_or(fallback.stick_led_color),
        stick_led_sequence: stick_led_sequence.unwrap_or(fallback.stick_led_sequence),
        tv_sound: tv_sound.unwrap_or(fallback.tv_sound),
        left_stick_dpad: left_stick_dpad.unwrap_or(fallback.left_stick_dpad),
        dim: dim.unwrap_or(fallback.dim),
        saturation: saturation.unwrap_or(fallback.saturation),
        contrast: contrast.unwrap_or(fallback.contrast),
        show_titles: show_titles.unwrap_or(fallback.show_titles),
        show_hidden: show_hidden.unwrap_or(fallback.show_hidden),
        battery_display: battery_display.unwrap_or(fallback.battery_display),
        wifi: wifi.unwrap_or(fallback.wifi),
        bluetooth: bluetooth.unwrap_or(fallback.bluetooth),
        ssh: ssh.unwrap_or(fallback.ssh),
        samba: samba.unwrap_or(fallback.samba),
        syncthing: syncthing.unwrap_or(fallback.syncthing),
        tailscale: tailscale.unwrap_or(fallback.tailscale),
        vpn,
        password,
        recents: Vec::new(),
        favorites: Vec::new(),
        shelf,
        shelf_cart,
        scale_gba: scale_gba.unwrap_or(fallback.scale_gba),
        scale_gb: scale_gb.unwrap_or(fallback.scale_gb),
        scale_gbc: scale_gbc.unwrap_or(fallback.scale_gbc),
        stretches: std::array::from_fn(|i| stretches[i].unwrap_or(fallback.stretches[i])),
        hidden_shelves: std::array::from_fn(|i| {
            hidden_shelves[i].unwrap_or(fallback.hidden_shelves[i])
        }),
    })
}

/// Splits a key like `shader_gbc` into the setting and the platform it is for.
fn per_platform(key: &str) -> Option<(&str, Platform)> {
    [
        "colour_correction",
        "shader_file",
        "shader",
        "bezel",
        "blending",
        "stretch",
        "hide_shelf",
    ]
    .into_iter()
    .find_map(|setting| {
        let rest = key.strip_prefix(setting)?.strip_prefix('_')?;
        Some((setting, Platform::from_key(rest)?))
    })
}

/// Whose settings a platform starts from when the card has none of its own: a card from before
/// GBC had its own row ran Game Boy Color games on the Game Boy's.
fn settings_parent(platform: Platform) -> Option<Platform> {
    match platform {
        Platform::Gbc => Some(Platform::Gb),
        _ => None,
    }
}

fn recent_value(value: &str) -> Option<Recent> {
    let (platform, stem) = value.split_once('/')?;
    if stem.is_empty() {
        return None;
    }
    Some(Recent {
        platform: Platform::from_key(platform)?,
        stem: stem.to_string(),
    })
}

fn offset(value: &str) -> Option<i16> {
    let n: i16 = value.parse().ok()?;
    if !(UTC_OFFSET_MIN..=UTC_OFFSET_MAX).contains(&n) {
        return None;
    }
    Some(n)
}

fn ff_speed_value(value: &str) -> Option<u8> {
    FF_SPEED_TEXT
        .iter()
        .position(|t| *t == value)
        .map(|i| FF_SPEEDS[i])
}

fn ff_speed_text(speed: u8) -> &'static str {
    let at = |speed| FF_SPEEDS.iter().position(|s| *s == speed);
    FF_SPEED_TEXT[at(speed).or(at(FF_SPEED_DEFAULT)).unwrap_or(0)]
}

fn level(value: &str, max: u8) -> Option<u8> {
    value.parse().ok().filter(|n| *n <= max)
}

fn flag(value: &str) -> Option<bool> {
    level(value, 1).map(|n| n == 1)
}
