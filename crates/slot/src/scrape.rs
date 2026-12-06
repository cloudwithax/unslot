//! Labels for the card's games, found online and drawn into `Labels/<system>/<game>.png`, where
//! the shelf already looks for them.
//!
//! A game is known by its CRC32 and by its file name, both, for coverage: the CRC finds a dump
//! however it is named, the name finds one the database does not list. libretro's databases give
//! the names, and libretro-thumbnails the logos and box art, for every system and with no account.
//! ScreenScraper is asked first when the card has `Config/screenscraper.conf`, the way ES-DE asks
//! it: the CRC, size and file name together, so it can match on any of them. It needs a developer
//! id of unslot's own, so it is off until one is there.

use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use slot_store::{write_scraped_esrb, Cart, Esrb, Platform};

use crate::json;

/// The databases fetched once and kept, under the card's System folder with the label cache.
pub const CACHE: &str = "System/Cache/Scraper";
pub const SS_CONF: &str = "Config/screenscraper.conf";
const DATS: &str = "https://raw.githubusercontent.com/libretro/libretro-database/master";
const THUMBS: &str = "https://thumbnails.libretro.com";
const SS_API: &str = "https://www.screenscraper.fr/api2/jeuInfos.php";
/// Bigger than any cartridge; a disc is matched by name instead of read whole.
const CRC_MAX: u64 = 64 << 20;
/// How many names a game is looked for under before it is given up on.
const NAMES: usize = 4;

/// libretro's sets for a system's games, the one to try first first, and ScreenScraper's id for
/// it, as Taizi has them.
pub fn source(platform: Platform, rom: &Path) -> (Vec<&'static str>, u32) {
    let ext = rom
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match platform {
        Platform::Gba => (vec!["Nintendo - Game Boy Advance"], 12),
        Platform::Gb if ext == "gbc" => {
            (vec!["Nintendo - Game Boy Color", "Nintendo - Game Boy"], 10)
        }
        Platform::Gb => (vec!["Nintendo - Game Boy", "Nintendo - Game Boy Color"], 9),
        Platform::Gbc if ext == "gb" => {
            (vec!["Nintendo - Game Boy", "Nintendo - Game Boy Color"], 9)
        }
        Platform::Gbc => (vec!["Nintendo - Game Boy Color", "Nintendo - Game Boy"], 10),
        Platform::Nes => (vec!["Nintendo - Nintendo Entertainment System"], 3),
        Platform::Snes => (vec!["Nintendo - Super Nintendo Entertainment System"], 4),
        Platform::Genesis => (vec!["Sega - Mega Drive - Genesis"], 1),
        Platform::MasterSystem => (vec!["Sega - Master System - Mark III"], 2),
        Platform::GameGear => (vec!["Sega - Game Gear"], 21),
        Platform::PcEngine => (vec!["NEC - PC Engine - TurboGrafx 16"], 31),
        Platform::NeoGeoPocket if ext == "ngp" => (
            vec!["SNK - Neo Geo Pocket", "SNK - Neo Geo Pocket Color"],
            25,
        ),
        Platform::NeoGeoPocket => (
            vec!["SNK - Neo Geo Pocket Color", "SNK - Neo Geo Pocket"],
            82,
        ),
        Platform::WonderSwan if ext == "ws" => {
            (vec!["Bandai - WonderSwan", "Bandai - WonderSwan Color"], 45)
        }
        Platform::WonderSwan => (vec!["Bandai - WonderSwan Color", "Bandai - WonderSwan"], 46),
        Platform::Lynx => (vec!["Atari - Lynx"], 28),
        Platform::PlayStation => (vec!["Sony - PlayStation"], 57),
        Platform::Arcade => (vec!["FBNeo - Arcade Games", "MAME"], 75),
        Platform::Cps1 => (vec!["FBNeo - Arcade Games", "MAME"], 6),
        Platform::Cps2 => (vec!["FBNeo - Arcade Games", "MAME"], 7),
        Platform::Cps3 => (vec!["FBNeo - Arcade Games", "MAME"], 8),
        Platform::NeoGeo => (vec!["SNK - Neo Geo", "FBNeo - Arcade Games"], 142),
        Platform::NeoGeoCd => (vec!["SNK - Neo Geo CD"], 70),
        Platform::Fds => (vec!["Nintendo - Family Computer Disk System"], 106),
        Platform::Nintendo64 => (vec!["Nintendo - Nintendo 64"], 14),
        Platform::VirtualBoy => (vec!["Nintendo - Virtual Boy"], 11),
        Platform::PokemonMini => (vec!["Nintendo - Pokemon Mini"], 211),
        Platform::GameAndWatch => (vec!["Handheld Electronic Game"], 52),
        Platform::Sega32x => (vec!["Sega - 32X"], 19),
        Platform::SegaCd => (vec!["Sega - Mega-CD - Sega CD"], 20),
        Platform::Sg1000 => (vec!["Sega - SG-1000"], 109),
        Platform::Dreamcast => (vec!["Sega - Dreamcast"], 23),
        Platform::PcEngineCd => (vec!["NEC - PC Engine CD - TurboGrafx-CD"], 114),
        Platform::SuperGrafx => (vec!["NEC - PC Engine SuperGrafx"], 105),
        Platform::PcFx => (vec!["NEC - PC-FX"], 72),
        Platform::Atari2600 => (vec!["Atari - 2600"], 26),
        Platform::Atari5200 => (vec!["Atari - 5200"], 40),
        Platform::Atari7800 => (vec!["Atari - 7800"], 41),
        Platform::Atari800 => (vec!["Atari - 8-bit Family"], 43),
        Platform::AtariSt => (vec!["Atari - ST"], 42),
        Platform::ColecoVision => (vec!["Coleco - ColecoVision"], 48),
        Platform::Intellivision => (vec!["Mattel - Intellivision"], 115),
        Platform::Vectrex => (vec!["GCE - Vectrex"], 102),
        Platform::Odyssey2 => (vec!["Magnavox - Odyssey2"], 104),
        Platform::ChannelF => (vec!["Fairchild - Channel F"], 80),
        Platform::Supervision => (vec!["Watara - Supervision"], 207),
        Platform::MegaDuck => (vec!["Welback - Mega Duck"], 90),
        Platform::Msx if ext == "mx2" => (vec!["Microsoft - MSX2", "Microsoft - MSX"], 116),
        Platform::Msx => (vec!["Microsoft - MSX", "Microsoft - MSX2"], 113),
        Platform::Commodore64 => (vec!["Commodore - 64"], 66),
        Platform::Amiga => (vec!["Commodore - Amiga"], 64),
        Platform::ZxSpectrum => (vec!["Sinclair - ZX Spectrum"], 76),
        Platform::AmstradCpc => (vec!["Amstrad - CPC"], 65),
        Platform::Dos => (vec!["DOS"], 135),
        Platform::Pc98 => (vec!["NEC - PC-98"], 208),
        Platform::X68000 => (vec!["Sharp - X68000"], 79),
        Platform::ScummVm => (vec!["ScummVM"], 123),
        Platform::Pico8 => (vec!["PICO-8"], 234),
        Platform::Tic80 => (vec!["TIC-80"], 222),
        Platform::Psp => (vec!["Sony - PlayStation Portable"], 61),
        Platform::Nds => (vec!["Nintendo - Nintendo DS"], 15),
        // Not games: nothing to look up.
        Platform::Ports | Platform::Apps => (vec![], 0),
    }
}

/// The disc systems', whose databases libretro keeps from redump rather than no-intro.
const REDUMP: &[&str] = &[
    "Sony - PlayStation",
    "Sony - PlayStation Portable",
    "Sega - Mega-CD - Sega CD",
    "Sega - Dreamcast",
    "NEC - PC Engine CD - TurboGrafx-CD",
    "NEC - PC-FX",
    "SNK - Neo Geo CD",
];

/// The systems no-intro and redump do not cover, whose databases libretro keeps in its own `dat`.
const OWN_DATS: &[&str] = &[
    "SNK - Neo Geo",
    "Handheld Electronic Game",
    "DOS",
    "NEC - PC-98",
    "ScummVM",
    "PICO-8",
    "TIC-80",
    "Sinclair - ZX Spectrum",
    "Amstrad - CPC",
];

fn dat_url(set: &str) -> String {
    // The arcade sets are named in the databases of the cores that run them.
    let path = match set {
        "FBNeo - Arcade Games" => "metadat/fbneo-split/FBNeo - Arcade Games".to_string(),
        "MAME" => "metadat/mame-nonmerged/MAME 2003-Plus".to_string(),
        _ if REDUMP.contains(&set) => format!("metadat/redump/{set}"),
        _ if OWN_DATS.contains(&set) => format!("dat/{set}"),
        _ => format!("metadat/no-intro/{set}"),
    };
    format!("{DATS}/{}.dat", encode(&path).replace("%2F", "/"))
}

pub fn esrb_dat_url(set: &str) -> String {
    format!("{DATS}/metadat/esrb/{}.dat", encode(set))
}

fn quoted_field<'a>(line: &'a str, key: &str) -> Option<&'a str> {
    let rest = line.strip_prefix(key)?.trim_start();
    let rest = rest.strip_prefix('"')?;
    let end = rest.rfind('"')?;
    Some(&rest[..end])
}

/// Parses a `libretro-database/metadat/esrb/*.dat` clrmamepro file, handling `esrb_rating` /
/// `esrb` appearing in any order relative to `name` inside each `game (` block.
pub fn parse_esrb_dat(text: &str) -> Vec<(String, Esrb)> {
    let mut out = Vec::new();
    let mut in_game = false;
    let mut name: Option<String> = None;
    let mut rating: Option<Esrb> = None;
    let flush = |out: &mut Vec<(String, Esrb)>, n: &mut Option<String>, r: &mut Option<Esrb>| {
        if let (Some(n), Some(r)) = (n.take(), r.take()) {
            out.push((n, r));
        } else {
            *n = None;
            *r = None;
        }
    };
    for line in text.lines().map(str::trim) {
        if line.starts_with("game (") {
            flush(&mut out, &mut name, &mut rating);
            in_game = true;
        } else if in_game && line == ")" {
            flush(&mut out, &mut name, &mut rating);
            in_game = false;
        } else if in_game {
            if let Some(val) = quoted_field(line, "name") {
                name = Some(val.to_string());
            } else if let Some(val) =
                quoted_field(line, "esrb_rating").or_else(|| quoted_field(line, "esrb"))
            {
                rating = Esrb::parse(val);
            }
        }
    }
    flush(&mut out, &mut name, &mut rating);
    out
}

/// libretro-thumbnails names a picture after the game, with what its filesystem forbids made `_`.
pub fn thumbnail_name(game: &str) -> String {
    game.chars()
        .map(|c| if "&*/:`<>?\\|\"".contains(c) { '_' } else { c })
        .collect()
}

fn thumb_url(set: &str, kind: &str, game: &str) -> String {
    format!(
        "{THUMBS}/{}/{kind}/{}.png",
        encode(set),
        encode(&thumbnail_name(game))
    )
}

/// Percent-encoding for a URL path segment.
fn encode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// A libretro database: which game each CRC32 is, and every game's name.
#[derive(Default, Debug)]
pub struct Dat {
    by_crc: HashMap<u32, String>,
    by_title: HashMap<String, Vec<String>>,
    names: std::collections::HashSet<String>,
}

/// Reads a clrmamepro dat as libretro writes them: `game (` blocks with a `name` and `rom` lines.
pub fn parse_dat(text: &str) -> Dat {
    let mut dat = Dat::default();
    let mut game: Option<String> = None;
    for line in text.lines().map(str::trim) {
        if line.starts_with("game (") {
            game = None;
        } else if let Some(rest) = line.strip_prefix("name \"") {
            let name = rest.trim_end_matches('"').to_string();
            if dat.names.insert(name.to_lowercase()) {
                dat.by_title
                    .entry(title_key(&name))
                    .or_default()
                    .push(name.clone());
            }
            game = Some(name);
        } else if line.starts_with("rom (") {
            let crc = line
                .split_whitespace()
                .skip_while(|w| *w != "crc")
                .nth(1)
                .and_then(|c| u32::from_str_radix(c, 16).ok());
            if let (Some(crc), Some(name)) = (crc, &game) {
                dat.by_crc.entry(crc).or_insert_with(|| name.clone());
            }
        }
    }
    dat
}

/// A name with its tags and punctuation gone, so `Pokemon - Emerald Version (USA, Europe)` and
/// `pokemon_emerald_version` meet.
pub fn title_key(name: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in name.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = (depth - 1).max(0),
            c if depth == 0 && c.is_alphanumeric() => out.extend(c.to_lowercase()),
            _ => {}
        }
    }
    out
}

/// How much a dump's tags are wanted: a release before a beta, the common regions first.
fn rank(name: &str) -> usize {
    let lower = name.to_lowercase();
    let region = ["(usa", "(world", "(europe", "(japan"]
        .iter()
        .position(|r| lower.contains(r))
        .unwrap_or(4);
    let unfinished = ["(beta", "(proto", "(demo", "(sample", "(pirate", "(hack"]
        .iter()
        .any(|t| lower.contains(t));
    region + usize::from(unfinished) * 10
}

impl Dat {
    /// The names a game might be listed under, best first: its CRC's, its file name as it is,
    /// then the games that share its title once tags are set aside.
    pub fn names_for(&self, crc: Option<u32>, stem: &str) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let mut add = |n: &str| {
            if !out.iter().any(|o| o == n) {
                out.push(n.to_string());
            }
        };
        if let Some(name) = crc.and_then(|c| self.by_crc.get(&c)) {
            add(name);
        }
        if self.names.contains(&stem.to_lowercase()) {
            add(stem);
        }
        let mut alike = self
            .by_title
            .get(&title_key(stem))
            .cloned()
            .unwrap_or_default();
        alike.sort_by_key(|n| rank(n));
        for name in alike.iter().take(NAMES) {
            add(name);
        }
        out
    }
}

/// The CRC32 of a cartridge, as the databases list it: of the whole file.
pub fn crc_of(rom: &Path) -> Option<u32> {
    let mut f = std::fs::File::open(rom).ok()?;
    if f.metadata().ok()?.len() > CRC_MAX {
        return None;
    }
    let mut hasher = crc32fast::Hasher::new();
    let mut buf = vec![0u8; 64 << 10];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Some(hasher.finalize())
}

fn is_disc(rom: &Path) -> bool {
    let ext = rom.extension().and_then(|e| e.to_str()).unwrap_or_default();
    [
        "cue", "chd", "pbp", "m3u", "iso", "gdi", "cdi", "ccd", "toc", "cso",
    ]
    .iter()
    .any(|d| ext.eq_ignore_ascii_case(d))
}

/// A ScreenScraper login: unslot's developer id, which every call needs, optionally the
/// player's own account, which raises their quota, and optionally preferred artwork region(s)
/// (`region=de` or `region=de,eu`).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct SsLogin {
    pub devid: String,
    pub devpassword: String,
    pub softname: String,
    pub ssid: Option<String>,
    pub sspassword: Option<String>,
    pub region: Option<String>,
}

/// unslot's own ScreenScraper developer id, built in when a release is made with one, from the
/// `UNSLOT_SS_DEVID` and `UNSLOT_SS_DEVPASSWORD` secrets. Never written in the source.
const BUILT_DEVID: Option<&str> = option_env!("UNSLOT_SS_DEVID");
const BUILT_DEVPASSWORD: Option<&str> = option_env!("UNSLOT_SS_DEVPASSWORD");

fn built_dev() -> Option<(&'static str, &'static str)> {
    BUILT_DEVID
        .zip(BUILT_DEVPASSWORD)
        .filter(|(id, pw)| !id.is_empty() && !pw.is_empty())
}

/// A `key=value` line's value in `Config/screenscraper.conf`.
fn conf_get(text: &str, key: &str) -> Option<String> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key))
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn ss_conf(root: &Path) -> String {
    std::fs::read_to_string(root.join(SS_CONF)).unwrap_or_default()
}

/// The login ScreenScraper is asked with: a developer id from `Config/screenscraper.conf`, else
/// the one built in, and the player's own account from the file. None with no developer id.
pub fn read_ss_conf(root: &Path) -> Option<SsLogin> {
    read_conf_with(root, built_dev())
}

fn read_conf_with(root: &Path, built: Option<(&str, &str)>) -> Option<SsLogin> {
    let text = ss_conf(root);
    let (devid, devpassword) = match (conf_get(&text, "devid"), conf_get(&text, "devpassword")) {
        (Some(id), Some(pw)) => (id, pw),
        _ => built.map(|(id, pw)| (id.to_string(), pw.to_string()))?,
    };
    Some(SsLogin {
        devid,
        devpassword,
        softname: conf_get(&text, "softname").unwrap_or_else(|| "unslot".into()),
        ssid: conf_get(&text, "ssid"),
        sspassword: conf_get(&text, "sspassword"),
        region: conf_get(&text, "region"),
    })
}

/// Whether Game Art can ask ScreenScraper, and as whom.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum SsState {
    /// No developer id and no login.
    Off,
    /// The player has signed in, but there is no developer id to call with.
    NoDevId(String),
    /// Asked first, as the player when they have signed in.
    On(Option<String>),
}

pub fn ss_state(root: &Path) -> SsState {
    let user = conf_get(&ss_conf(root), "ssid");
    match (read_ss_conf(root), user) {
        (Some(_), user) => SsState::On(user),
        (None, Some(user)) => SsState::NoDevId(user),
        (None, None) => SsState::Off,
    }
}

/// Saves the player's ScreenScraper login, keeping whatever else the file says. An empty user
/// signs them out.
pub fn save_ss_login(root: &Path, user: &str, password: &str) -> std::io::Result<()> {
    let text = ss_conf(root);
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
        let ours = match line.split_once('=') {
            Some((k, _)) => matches!(k.trim(), "ssid" | "sspassword"),
            None => false,
        };
        if !ours {
            lines.push(line.to_string());
        }
    }
    if !user.is_empty() {
        lines.push(format!("ssid={user}"));
        lines.push(format!("sspassword={password}"));
    }
    let mut out = lines.join("\n");
    out.push('\n');
    std::fs::create_dir_all(root.join("Config"))?;
    slot_store::atomic_write(&root.join(SS_CONF), out.as_bytes())
}

/// The `jeuInfos` call ES-DE makes: the CRC, size and file name together, so ScreenScraper can
/// match on whichever it knows.
pub fn ss_url(login: &SsLogin, system: u32, crc: Option<u32>, size: u64, file: &str) -> String {
    let mut q = vec![
        ("devid", login.devid.clone()),
        ("devpassword", login.devpassword.clone()),
        ("softname", login.softname.clone()),
        ("output", "json".into()),
        ("systemeid", system.to_string()),
        ("romtype", "rom".into()),
        ("romnom", file.to_string()),
        ("romtaille", size.to_string()),
    ];
    if let Some(crc) = crc {
        q.push(("crc", format!("{crc:08X}")));
    }
    if let (Some(id), Some(pw)) = (&login.ssid, &login.sspassword) {
        q.push(("ssid", id.clone()));
        q.push(("sspassword", pw.clone()));
    }
    let query: Vec<String> = q
        .iter()
        .map(|(k, v)| format!("{k}={}", encode(v)))
        .collect();
    format!("{SS_API}?{}", query.join("&"))
}

const DEFAULT_REGIONS: [&str; 6] = ["wor", "us", "eu", "ss", "jp", ""];

/// The URL of a game's media of `kind` (`wheel` for its logo, `box-2D` for its box) in a
/// `jeuInfos` answer, the world's or the common regions' first.
pub fn ss_media(text: &str, kind: &str) -> Option<String> {
    ss_media_for(text, kind, None)
}

/// Like `ss_media`, prioritizing any region code(s) in `preferred` (e.g. `"de"` or `"de,eu"`,
/// case-insensitive) ahead of the default fallback order.
pub fn ss_media_for(text: &str, kind: &str, preferred: Option<&str>) -> Option<String> {
    let medias = &text[text.find("\"medias\"")?..];
    let found: Vec<(String, String)> = medias
        .split('}')
        .filter(|m| {
            json::string(m, "type")
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case(kind))
        })
        .filter_map(|m| {
            Some((
                json::string(m, "region").unwrap_or_default(),
                json::string(m, "url")?,
            ))
        })
        .collect();
    if let Some(pref) = preferred {
        for r in pref.split(',').map(str::trim).filter(|r| !r.is_empty()) {
            if let Some((_, url)) = found
                .iter()
                .find(|(region, _)| region.eq_ignore_ascii_case(r))
            {
                return Some(url.clone());
            }
        }
    }
    DEFAULT_REGIONS
        .iter()
        .find_map(|r| {
            found
                .iter()
                .find(|(region, _)| region.eq_ignore_ascii_case(r))
        })
        .or(found.first())
        .map(|(_, url)| url.clone())
}

/// Extracts an ESRB rating from ScreenScraper's `jeuInfos` `"classifications"` array.
pub fn ss_esrb(text: &str) -> Option<Esrb> {
    let at = text.find("\"classifications\"")?;
    let after = &text[at..];
    let start = after.find('[')?;
    let rest = &after[start + 1..];
    let end = rest.find(']')?;
    for obj in rest[..end].split('}') {
        if json::string(obj, "type").is_some_and(|t| t.eq_ignore_ascii_case("esrb")) {
            let raw = json::string(obj, "texte").or_else(|| json::string(obj, "text"));
            if let Some(rating) = raw.as_deref().and_then(Esrb::parse) {
                return Some(rating);
            }
        }
    }
    None
}

/// Fetching, as the worker does it.
pub trait Fetch: Send {
    /// What is at `url`: `Ok(None)` when there is nothing there, `Err` when the network failed.
    fn get(&mut self, url: &str) -> Result<Option<Vec<u8>>, String>;
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct ScrapeView {
    pub running: bool,
    pub done: usize,
    pub total: usize,
    pub current: Option<String>,
    /// The games given a label since slot started, in the order they got one. The app puts
    /// each on its cart as it appears here.
    pub made: Vec<(Platform, String)>,
    /// Games looked for and not found.
    pub missed: usize,
    /// Games the last run passed over because ScreenScraper turned them away, with a 403 or
    /// another error of its own. They are skipped, not stopped on, and libretro still gets its
    /// turn at them.
    pub skipped: usize,
    pub error: Option<String>,
}

/// The handle the app keeps.
pub struct Scraper {
    jobs: Sender<Vec<Cart>>,
    view: Arc<Mutex<ScrapeView>>,
}

impl Scraper {
    pub fn spawn(fetch: Box<dyn Fetch>, root: &Path) -> Scraper {
        let (jobs, rx) = channel();
        let view = Arc::new(Mutex::new(ScrapeView::default()));
        let shared = view.clone();
        let root = root.to_path_buf();
        let spawned = std::thread::Builder::new()
            .name("slot-scraper".into())
            .spawn(move || work(fetch, root, rx, shared));
        if let Err(e) = spawned {
            eprintln!("slot: scraper: {e}");
        }
        Scraper { jobs, view }
    }

    /// The scraper for this build: the internet on the device, pretend art anywhere else.
    pub fn for_card(root: &Path) -> Scraper {
        #[cfg(all(feature = "device", unix))]
        let fetch: Box<dyn Fetch> = Box::new(Curl);
        #[cfg(not(all(feature = "device", unix)))]
        let fetch: Box<dyn Fetch> = Box::new(SimFetch);
        Scraper::spawn(fetch, root)
    }

    /// Finds labels for `carts`.
    pub fn fetch(&self, carts: Vec<Cart>) {
        let mut view = self.view.lock().unwrap_or_else(|e| e.into_inner());
        if view.running || carts.is_empty() {
            return;
        }
        // Reserve the job before returning so standby cannot expire before the worker starts.
        view.running = true;
        view.total = carts.len();
        view.done = 0;
        view.error = None;
        if self.jobs.send(carts).is_err() {
            view.running = false;
        }
    }

    pub fn view(&self) -> ScrapeView {
        self.view.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Forgets the labels made so far and what the last search came to, once they are cleared.
    pub fn forget(&self) {
        let mut view = self.view.lock().unwrap_or_else(|e| e.into_inner());
        *view = ScrapeView {
            running: view.running,
            ..ScrapeView::default()
        };
    }
}

fn work(
    mut fetch: Box<dyn Fetch>,
    root: PathBuf,
    jobs: Receiver<Vec<Cart>>,
    view: Arc<Mutex<ScrapeView>>,
) {
    // Finding art goes on while a game plays, so it gives way to the game for the CPU. Linux
    // keeps a nice value for each thread, and 0 is this one.
    #[cfg(target_os = "linux")]
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 10);
    }
    let set =
        |f: &mut dyn FnMut(&mut ScrapeView)| f(&mut view.lock().unwrap_or_else(|e| e.into_inner()));
    let mut dats: HashMap<&'static str, Dat> = HashMap::new();
    while let Ok(carts) = jobs.recv() {
        // Read afresh each time, so a login typed in since is used.
        let login = read_ss_conf(&root);
        // Art comes from RomM instead, when the player has chosen it. Its library is asked for
        // once a run.
        let romm = Some(crate::romm::read(&root)).filter(crate::romm::Conf::art_from_romm);
        let (mut library, mut http) = (None, crate::romm::for_build());
        let total = carts.len();
        set(&mut |v| {
            v.running = true;
            v.done = 0;
            v.total = total;
            v.error = None;
            v.skipped = 0;
        });
        for cart in carts {
            set(&mut |v| v.current = Some(cart.stem.clone()));
            // A game that has its label only wants its info, and its art is left as it is.
            if cart.label.is_some() {
                if romm.is_none() && info_only(&mut *fetch, &root, login.as_ref(), &cart).is_err() {
                    set(&mut |v| v.skipped += 1);
                }
                set(&mut |v| v.done += 1);
                continue;
            }
            let found = match &romm {
                Some(conf) => {
                    crate::romm::label_for(&mut *http, conf, &mut library, &cart).map(|png| Found {
                        png,
                        render: None,
                        turned_away: false,
                    })
                }
                None => label_for(&mut *fetch, &root, &mut dats, login.as_ref(), &cart),
            };
            match found {
                Ok(found) => match found.png {
                    Some(png) => {
                        let dir = root.join("Labels").join(cart.platform.dir_name());
                        let path = dir.join(format!("{}.png", cart.stem));
                        let renders = dir.join(slot_ui::RENDERS);
                        let written = match &found.render {
                            Some(render) => std::fs::create_dir_all(&renders).and_then(|()| {
                                std::fs::write(renders.join(format!("{}.png", cart.stem)), render)
                            }),
                            None => std::fs::create_dir_all(&dir),
                        };
                        let written = written.and_then(|()| std::fs::write(&path, png));
                        match written {
                            Ok(()) => set(&mut |v| v.made.push((cart.platform, cart.stem.clone()))),
                            Err(e) => {
                                set(&mut |v| v.error = Some(format!("{}: {e}", path.display())))
                            }
                        }
                    }
                    // A game ScreenScraper would not answer for is skipped, not missed: it was
                    // never really looked for, and another run can pick it up where it left off.
                    None if found.turned_away => set(&mut |v| v.skipped += 1),
                    None => set(&mut |v| v.missed += 1),
                },
                Err(e) => {
                    eprintln!("slot: scraper: {e}");
                    set(&mut |v| v.error = Some(e.clone()));
                    break;
                }
            }
            set(&mut |v| v.done += 1);
        }
        set(&mut |v| {
            v.running = false;
            v.current = None;
        });
    }
}

/// Takes every label off the card, with the pictures of real carts beside them, the databases
/// kept for finding them and the faces drawn from them, so the next search starts afresh. It
/// answers how many labels went.
pub fn clear(root: &Path) -> usize {
    let mut gone = 0;
    for platform in Platform::ALL {
        let dir = root.join("Labels").join(platform.dir_name());
        let _ = std::fs::remove_dir_all(dir.join(slot_ui::RENDERS));
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let path = entry.path();
            let png = path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("png"));
            if png && path.is_file() && std::fs::remove_file(&path).is_ok() {
                gone += 1;
            }
        }
    }
    let _ = std::fs::remove_dir_all(root.join(CACHE));
    let _ = std::fs::remove_dir_all(root.join(crate::label_cache::DIR));
    gone
}

/// Keeps the info ScreenScraper has for a game that already has its label, asking for nothing
/// else. An error is ScreenScraper's, to be skipped; a game it does not know, or a system it
/// does not cover, is written down as asked so it is not asked again.
fn info_only(
    fetch: &mut dyn Fetch,
    root: &Path,
    login: Option<&SsLogin>,
    cart: &Cart,
) -> Result<(), String> {
    let Some(login) = login else {
        return Ok(());
    };
    let (_, system) = source(cart.platform, &cart.rom);
    let mut info = crate::info::GameInfo::default();
    if system != 0 {
        let crc = match is_disc(&cart.rom) {
            false => crc_of(&cart.rom),
            true => None,
        };
        let size = std::fs::metadata(&cart.rom).map(|m| m.len()).unwrap_or(0);
        let file = cart
            .rom
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or(&cart.stem);
        if let Some(answer) = fetch.get(&ss_url(login, system, crc, size, file))? {
            let answer = String::from_utf8_lossy(&answer);
            info = crate::info::from_screenscraper(&answer, login.region.as_deref())
                .unwrap_or_default();
        }
    }
    crate::info::write(root, cart.platform, &cart.stem, &info).map_err(|e| e.to_string())
}

/// What one game's search came to: its label once drawn, a picture of its real cart to draw in
/// place of the model, and whether ScreenScraper was the one that turned it away.
struct Found {
    png: Option<Vec<u8>>,
    render: Option<Vec<u8>>,
    turned_away: bool,
}

/// A label for one game, or none when no art for it turned up.
fn label_for(
    fetch: &mut dyn Fetch,
    root: &Path,
    dats: &mut HashMap<&'static str, Dat>,
    login: Option<&SsLogin>,
    cart: &Cart,
) -> Result<Found, String> {
    let (sets, system) = source(cart.platform, &cart.rom);
    // A disc's crc is not what ScreenScraper knows it by.
    let crc = match is_disc(&cart.rom) {
        false => crc_of(&cart.rom),
        true => None,
    };
    let png = |bytes: Option<Vec<u8>>| bytes.filter(|b| b.starts_with(b"\x89PNG"));
    let (mut logo, mut boxart, mut texture, mut render) = (None, None, None, None);
    let mut turned_away = false;

    if let Some(login) = login {
        let size = std::fs::metadata(&cart.rom).map(|m| m.len()).unwrap_or(0);
        let file = cart
            .rom
            .file_name()
            .and_then(|f| f.to_str())
            .unwrap_or(&cart.stem);
        // ScreenScraper refusing a game—a 403, a quota used up, an outage—is that game's
        // trouble and not the run's: it is passed over, and libretro still gets its turn.
        let with_render = slot_ui::has_real_media(cart.platform);
        match ss_art(fetch, login, system, crc, size, file, with_render) {
            Ok(art) => {
                if let Some(rating) = art.esrb {
                    let _ = write_scraped_esrb(root, cart.platform, &cart.stem, rating);
                }
                let info = art.info.unwrap_or_default();
                let _ = crate::info::write(root, cart.platform, &cart.stem, &info);
                logo = png(art.logo);
                boxart = art.boxart;
                texture = art.texture;
                // Only a clean cutout stands in for the model; a photo on its ground does not.
                render = png(art.render).filter(|b| slot_ui::is_cutout(b));
            }
            Err(e) => {
                eprintln!(
                    "slot: scraper: ScreenScraper passed {} over: {e}",
                    cart.stem
                );
                turned_away = true;
            }
        }
    }

    for set in sets {
        if logo.is_some() || texture.is_some() || render.is_some() {
            break;
        }
        let dat = load_dat(fetch, root, dats, set)?;
        // An arcade set is looked for by its game's name, which is what the databases and
        // libretro-thumbnails call it, not by the zip's.
        let stem = cart.shelf_name();
        let mut names = dat.names_for(crc, stem);
        if !names.iter().any(|n| n == stem) {
            names.push(stem.to_string());
        }
        for name in names.iter().take(NAMES + 2) {
            logo = png(fetch.get(&thumb_url(set, "Named_Logos", name))?);
            if boxart.is_none() {
                boxart = png(fetch.get(&thumb_url(set, "Named_Boxarts", name))?);
            }
            if logo.is_some() {
                break;
            }
        }
    }

    let (w, h) = slot_ui::label_size(cart);
    let hue = slot_ui::hue_of(slot_ui::label_colour(&slot_ui::label_text(cart)));
    let made = |logo, boxart| slot_ui::scraped_label(logo, boxart, hue, w * 2, h * 2);
    // The real label first, as scanned off the cart; then one made from the logo or the box. A
    // render alone still makes one, so the cart is known to have art.
    let png = texture
        .as_deref()
        .and_then(|scan| made(None, Some(scan)))
        .or_else(|| made(logo.as_deref(), boxart.as_deref()))
        .or_else(|| made(None, render.as_deref()));
    Ok(Found {
        png,
        render,
        turned_away,
    })
}

/// All art choices ScreenScraper / libretro can offer for a single cart inside Cart Studio.
#[derive(Clone, Default)]
pub struct StudioArt {
    /// Whole-cart ScreenScraper `support-2D` cutout PNG.
    pub render: Option<Vec<u8>>,
    /// Real scanned label (`support-texture`), fitted to 2x label size as PNG.
    pub real: Option<Vec<u8>>,
    /// Raw transparent logo PNG (`wheel` / `Named_Logos`) so `Label Color` can recolor it live.
    pub logo: Option<Vec<u8>>,
    /// Composed `Logo + Gradient` PNG (tagged with `slot-label`).
    pub logo_label: Option<Vec<u8>>,
    /// Composed `Box Art` PNG (`box-2D` / `Named_Boxarts` cropped to label well).
    pub box_label: Option<Vec<u8>>,
    /// Why a source gave nothing, one short line each, for Cart Studio to show.
    pub problems: Vec<String>,
}

/// Fetches every available ScreenScraper + libretro art choice for `cart`, for Cart Studio.
pub fn studio_fetch(root: &Path, cart: &Cart) -> Result<StudioArt, String> {
    let mut fetch = default_fetch();
    let mut dats = HashMap::new();
    let login = read_ss_conf(root);
    studio_fetch_with(&mut *fetch, root, &mut dats, login.as_ref(), cart)
}

fn default_fetch() -> Box<dyn Fetch> {
    #[cfg(all(feature = "device", unix))]
    {
        Box::new(Curl)
    }
    #[cfg(not(all(feature = "device", unix)))]
    {
        Box::new(SimFetch)
    }
}

fn studio_fetch_with(
    fetch: &mut dyn Fetch,
    root: &Path,
    dats: &mut HashMap<&'static str, Dat>,
    login: Option<&SsLogin>,
    cart: &Cart,
) -> Result<StudioArt, String> {
    let (sets, system) = source(cart.platform, &cart.rom);
    let crc = match is_disc(&cart.rom) {
        false => crc_of(&cart.rom),
        true => None,
    };
    let png = |bytes: Option<Vec<u8>>| bytes.filter(|b| b.starts_with(b"\x89PNG"));
    let (mut logo, mut boxart, mut texture, mut render) = (None, None, None, None);
    let mut problems = Vec::new();

    if let Some(login) = login {
        if system != 0 {
            let size = std::fs::metadata(&cart.rom).map(|m| m.len()).unwrap_or(0);
            let file = cart
                .rom
                .file_name()
                .and_then(|f| f.to_str())
                .unwrap_or(&cart.stem);
            let with_render = slot_ui::has_real_media(cart.platform);
            match ss_art(fetch, login, system, crc, size, file, with_render) {
                Ok(art) => {
                    logo = png(art.logo);
                    boxart = art.boxart;
                    texture = art.texture;
                    render = png(art.render).filter(|b| slot_ui::is_cutout(b));
                    if logo.is_none() && boxart.is_none() && texture.is_none() && render.is_none() {
                        problems.push("ScreenScraper has no art for this game".to_string());
                    }
                }
                Err(e) => problems.push(format!("ScreenScraper failed: {e}")),
            }
        }
    }

    let (had_logo, had_box) = (logo.is_some(), boxart.is_some());
    let mut asked_libretro = false;
    let mut libretro_error = None;
    for set in sets {
        if logo.is_some() && boxart.is_some() {
            break;
        }
        asked_libretro = true;
        let dat = match load_dat(fetch, root, dats, set) {
            Ok(dat) => dat,
            Err(e) => {
                libretro_error.get_or_insert(e);
                continue;
            }
        };
        let stem = cart.shelf_name();
        let mut names = dat.names_for(crc, stem);
        if !names.iter().any(|n| n == stem) {
            names.push(stem.to_string());
        }
        for name in names.iter().take(NAMES + 2) {
            if logo.is_none() {
                match fetch.get(&thumb_url(set, "Named_Logos", name)) {
                    Ok(bytes) => logo = png(bytes),
                    Err(e) => {
                        libretro_error.get_or_insert(e);
                    }
                }
            }
            if boxart.is_none() {
                match fetch.get(&thumb_url(set, "Named_Boxarts", name)) {
                    Ok(bytes) => boxart = bytes,
                    Err(e) => {
                        libretro_error.get_or_insert(e);
                    }
                }
            }
            if logo.is_some() && boxart.is_some() {
                break;
            }
        }
    }
    let libretro_found = (logo.is_some() && !had_logo) || (boxart.is_some() && !had_box);
    if asked_libretro && !libretro_found {
        problems.push(match libretro_error {
            Some(e) => format!("libretro failed: {e}"),
            None => "libretro has no logo or box art for this game".to_string(),
        });
    }

    let found = logo.is_some() || boxart.is_some() || texture.is_some() || render.is_some();
    if login.is_none() && !found {
        problems.push("No ScreenScraper login set up".to_string());
    }

    let (w, h) = slot_ui::label_size(cart);
    let hue = slot_ui::hue_of(slot_ui::label_colour(&slot_ui::label_text(cart)));
    let real = texture
        .as_deref()
        .and_then(|scan| slot_ui::scraped_label(None, Some(scan), hue, w * 2, h * 2));
    let logo_label = logo
        .as_deref()
        .and_then(|l| slot_ui::scraped_label(Some(l), boxart.as_deref(), hue, w * 2, h * 2));
    let box_label = boxart
        .as_deref()
        .and_then(|b| slot_ui::scraped_label(None, Some(b), hue, w * 2, h * 2));

    Ok(StudioArt {
        render,
        real,
        logo,
        logo_label,
        box_label,
        problems,
    })
}

/// ScreenScraper's art for one game: its logo, its box, the scan of its cart's label and a
/// render of the whole cart, any of which may be missing.
#[derive(Default)]
struct SsArt {
    logo: Option<Vec<u8>>,
    boxart: Option<Vec<u8>>,
    texture: Option<Vec<u8>>,
    render: Option<Vec<u8>>,
    esrb: Option<Esrb>,
    info: Option<crate::info::GameInfo>,
}

/// ScreenScraper's logo and box art for one game, fetched from the `jeuInfos` answer. An error
/// here is ScreenScraper's, so the caller skips only this game and lets libretro have it.
fn ss_art(
    fetch: &mut dyn Fetch,
    login: &SsLogin,
    system: u32,
    crc: Option<u32>,
    size: u64,
    file: &str,
    with_render: bool,
) -> Result<SsArt, String> {
    let mut art = SsArt::default();
    let Some(answer) = fetch.get(&ss_url(login, system, crc, size, file))? else {
        return Ok(art);
    };
    let answer = String::from_utf8_lossy(&answer);
    art.esrb = ss_esrb(&answer);
    art.info = crate::info::from_screenscraper(&answer, login.region.as_deref());
    let region = login.region.as_deref();
    if let Some(url) = ss_media_for(&answer, "wheel", region) {
        art.logo = fetch.get(&url).ok().flatten();
    }
    if let Some(url) = ss_media_for(&answer, "box-2D", region) {
        art.boxart = fetch.get(&url).ok().flatten();
    }
    // The physical media: the label as scanned, and the cart or disc drawn whole where it is one.
    if let Some(url) = ss_media_for(&answer, "support-texture", region) {
        art.texture = fetch.get(&url).ok().flatten();
    }
    if let Some(url) = ss_media_for(&answer, "support-2D", region).filter(|_| with_render) {
        art.render = fetch.get(&url).ok().flatten();
    }
    Ok(art)
}

/// A set's database, from memory, the card, or libretro, in that order.
fn load_dat<'a>(
    fetch: &mut dyn Fetch,
    root: &Path,
    dats: &'a mut HashMap<&'static str, Dat>,
    set: &'static str,
) -> Result<&'a Dat, String> {
    if !dats.contains_key(set) {
        let path = root.join(CACHE).join(format!("{set}.dat"));
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => {
                let bytes = fetch.get(&dat_url(set))?.unwrap_or_default();
                if !bytes.is_empty() {
                    let _ = std::fs::create_dir_all(root.join(CACHE));
                    let _ = std::fs::write(&path, &bytes);
                }
                String::from_utf8_lossy(&bytes).into_owned()
            }
        };
        dats.insert(set, parse_dat(&text));
    }
    Ok(&dats[set])
}

/// The internet, through BaseOS's curl.
#[cfg(all(feature = "device", unix))]
struct Curl;

#[cfg(all(feature = "device", unix))]
impl Fetch for Curl {
    fn get(&mut self, url: &str) -> Result<Option<Vec<u8>>, String> {
        let tmp = std::env::temp_dir().join(format!(
            "slot-scrape-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        let out = std::process::Command::new("curl")
            .args([
                "-sSL",
                "--connect-timeout",
                "15",
                "--max-time",
                "90",
                "-w",
                "%{http_code}",
                "-o",
            ])
            .arg(&tmp)
            .arg(url)
            .stdin(std::process::Stdio::null())
            .output()
            .map_err(|e| format!("curl: {e}"))?;
        let code = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let body = std::fs::read(&tmp).unwrap_or_default();
        let _ = std::fs::remove_file(&tmp);
        match code.as_str() {
            "200" => Ok(Some(body)),
            // ScreenScraper says it does not know a game with a 404 or a 400.
            "404" | "400" | "430" => Ok(None),
            _ if !out.status.success() => Err("The art servers could not be reached".into()),
            other => Err(format!("The art server answered {other}")),
        }
    }
}

/// Pretend art for the desktop and the tests: a libretro database knowing one game per system by
/// the CRC of a ROM of eight zero bytes, and a logo and box for each game it knows.
pub struct SimFetch;

impl SimFetch {
    pub const CRC_ZEROS8: u32 = 0x6522_DF69;

    pub fn logo() -> Vec<u8> {
        sim_png(32, 8, [255, 255, 255, 255])
    }
}

fn sim_png(w: u32, h: u32, px: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgba);
        enc.set_depth(png::BitDepth::Eight);
        let data: Vec<u8> = (0..w * h).flat_map(|_| px).collect();
        if let Ok(mut writer) = enc.write_header() {
            let _ = writer.write_image_data(&data);
        }
    }
    out
}

impl Fetch for SimFetch {
    fn get(&mut self, url: &str) -> Result<Option<Vec<u8>>, String> {
        if url.contains("metadat/esrb/") && url.ends_with(".dat") {
            return Ok(Some(
                b"game (\n\tname \"Pretend Game (USA)\"\n\tesrb_rating \"E - Everyone\"\n)\n"
                    .to_vec(),
            ));
        }
        if url.ends_with(".dat") {
            return Ok(Some(
                format!(
                    "game (\n\tname \"Pretend Game (USA)\"\n\trom ( name \"Pretend Game (USA).bin\" size 8 crc {:08X} )\n)\n",
                    SimFetch::CRC_ZEROS8
                )
                .into_bytes(),
            ));
        }
        if url.contains("Pretend%20Game%20%28USA%29") {
            return Ok(Some(match url.contains("Named_Logos") {
                true => SimFetch::logo(),
                false => sim_png(16, 16, [200, 40, 40, 255]),
            }));
        }
        Ok(None)
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct EsrbView {
    pub running: bool,
    pub done: usize,
    pub total: usize,
    pub rated: usize,
    pub error: Option<String>,
}

type EsrbJob = (Vec<Cart>, HashMap<(Platform, String), Esrb>);

pub struct EsrbScraper {
    jobs: Sender<EsrbJob>,
    view: Arc<Mutex<EsrbView>>,
}

impl EsrbScraper {
    pub fn spawn(fetch: Box<dyn Fetch>, root: &Path) -> EsrbScraper {
        let (jobs, rx) = channel();
        let view = Arc::new(Mutex::new(EsrbView::default()));
        let shared = view.clone();
        let root = root.to_path_buf();
        let spawned = std::thread::Builder::new()
            .name("slot-esrb-scraper".into())
            .spawn(move || work_esrb(fetch, root, rx, shared));
        if let Err(e) = spawned {
            eprintln!("slot: esrb scraper: {e}");
        }
        EsrbScraper { jobs, view }
    }

    pub fn for_card(root: &Path) -> EsrbScraper {
        #[cfg(all(feature = "device", unix))]
        let fetch: Box<dyn Fetch> = Box::new(Curl);
        #[cfg(not(all(feature = "device", unix)))]
        let fetch: Box<dyn Fetch> = Box::new(SimFetch);
        EsrbScraper::spawn(fetch, root)
    }

    pub fn fetch(&self, carts: Vec<Cart>, existing: HashMap<(Platform, String), Esrb>) {
        let mut view = self.view.lock().unwrap_or_else(|e| e.into_inner());
        let missing: Vec<Cart> = carts
            .into_iter()
            .filter(|c| {
                !matches!(c.platform, Platform::Ports | Platform::Apps)
                    && !existing.contains_key(&(c.platform, c.stem.clone()))
            })
            .collect();
        if view.running || missing.is_empty() {
            return;
        }
        view.running = true;
        view.total = missing.len();
        view.done = 0;
        view.rated = 0;
        view.error = None;
        if self.jobs.send((missing, existing)).is_err() {
            view.running = false;
        }
    }

    pub fn view(&self) -> EsrbView {
        self.view.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

struct EsrbIndex {
    exact: HashMap<String, Esrb>,
    by_key: HashMap<String, Esrb>,
}

impl EsrbIndex {
    fn from_entries(entries: Vec<(String, Esrb)>) -> Self {
        let mut exact = HashMap::new();
        let mut by_key = HashMap::new();
        for (name, esrb) in entries {
            exact.entry(name.to_ascii_lowercase()).or_insert(esrb);
            by_key.entry(title_key(&name)).or_insert(esrb);
        }
        EsrbIndex { exact, by_key }
    }

    fn lookup(&self, cart: &Cart) -> Option<Esrb> {
        let candidates = [cart.shelf_name(), cart.stem.as_str(), cart.title.as_str()];
        for c in candidates {
            if let Some(&r) = self.exact.get(&c.to_ascii_lowercase()) {
                return Some(r);
            }
        }
        for c in candidates {
            let key = title_key(c);
            if !key.is_empty() {
                if let Some(&r) = self.by_key.get(&key) {
                    return Some(r);
                }
            }
        }
        None
    }
}

fn load_esrb_dat<'a>(
    fetch: &mut dyn Fetch,
    root: &Path,
    cache: &'a mut HashMap<&'static str, EsrbIndex>,
    set: &'static str,
) -> Result<&'a EsrbIndex, String> {
    if !cache.contains_key(set) {
        let path = root.join(CACHE).join(format!("esrb-{set}.dat"));
        let text = match std::fs::read_to_string(&path) {
            Ok(text) => text,
            Err(_) => {
                let bytes = fetch.get(&esrb_dat_url(set))?.unwrap_or_default();
                if !bytes.is_empty() {
                    let _ = std::fs::create_dir_all(root.join(CACHE));
                    let _ = std::fs::write(&path, &bytes);
                }
                String::from_utf8_lossy(&bytes).into_owned()
            }
        };
        cache.insert(set, EsrbIndex::from_entries(parse_esrb_dat(&text)));
    }
    Ok(&cache[set])
}

fn work_esrb(
    mut fetch: Box<dyn Fetch>,
    root: PathBuf,
    jobs: Receiver<EsrbJob>,
    view: Arc<Mutex<EsrbView>>,
) {
    let set =
        |f: &mut dyn FnMut(&mut EsrbView)| f(&mut view.lock().unwrap_or_else(|e| e.into_inner()));
    let mut cache: HashMap<&'static str, EsrbIndex> = HashMap::new();
    while let Ok((carts, _existing)) = jobs.recv() {
        let login = read_ss_conf(&root);
        let total = carts.len();
        set(&mut |v| {
            v.running = true;
            v.done = 0;
            v.total = total;
            v.rated = 0;
            v.error = None;
        });
        for cart in carts {
            let (sets, system) = source(cart.platform, &cart.rom);
            let mut found = None;
            for set_name in sets {
                match load_esrb_dat(&mut *fetch, &root, &mut cache, set_name) {
                    Ok(idx) => {
                        if let Some(r) = idx.lookup(&cart) {
                            found = Some(r);
                            break;
                        }
                    }
                    Err(e) => {
                        set(&mut |v| v.error = Some(e.clone()));
                        found = None;
                        break;
                    }
                }
            }
            if found.is_none() {
                if let Some(login) = &login {
                    let size = std::fs::metadata(&cart.rom).map(|m| m.len()).unwrap_or(0);
                    let file = cart
                        .rom
                        .file_name()
                        .and_then(|f| f.to_str())
                        .unwrap_or(&cart.stem);
                    let crc = crc_of(&cart.rom);
                    if let Ok(Some(bytes)) = fetch.get(&ss_url(login, system, crc, size, file)) {
                        let body = String::from_utf8_lossy(&bytes);
                        found = ss_esrb(&body);
                    }
                }
            }
            if let Some(rating) = found {
                if write_scraped_esrb(&root, cart.platform, &cart.stem, rating).is_ok() {
                    set(&mut |v| v.rated += 1);
                }
            }
            set(&mut |v| v.done += 1);
        }
        set(&mut |v| v.running = false);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAT: &str = r#"clrmamepro (
	name "Nintendo - Game Boy Advance"
)

game (
	name "Pokemon - Emerald Version (USA, Europe)"
	rom ( name "Pokemon - Emerald Version (USA, Europe).gba" size 16777216 crc 1F1C08FB md5 X sha1 Y )
)
game (
	name "Pokemon - Emerald Version (Japan)"
	rom ( name "Pokemon - Emerald Version (Japan).gba" size 16777216 crc 4881F3F8 md5 X sha1 Y )
)
game (
	name "Pokemon - Emerald Version (USA) (Beta)"
	rom ( name "Pokemon - Emerald Version (USA) (Beta).gba" size 16777216 crc 0BADBEEF md5 X sha1 Y )
)
"#;

    struct Down;

    impl Fetch for Down {
        fn get(&mut self, _: &str) -> Result<Option<Vec<u8>>, String> {
            Err("The art servers could not be reached".into())
        }
    }

    fn studio_cart(stem: &str) -> Cart {
        Cart {
            platform: Platform::Gba,
            stem: stem.into(),
            rom: format!("/nonexistent/{stem}.gba").into(),
            label: None,
            title: stem.into(),
            code: String::new(),
            shell: None,
        }
    }

    fn studio_problems(fetch: &mut dyn Fetch, login: Option<&SsLogin>, stem: &str) -> Vec<String> {
        let root =
            std::env::temp_dir().join(format!("slot-studio-test-{}-{stem}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let art = studio_fetch_with(fetch, &root, &mut HashMap::new(), login, &studio_cart(stem));
        let _ = std::fs::remove_dir_all(&root);
        art.map(|a| a.problems).unwrap_or_else(|e| vec![e])
    }

    fn login() -> SsLogin {
        SsLogin {
            devid: "dev".into(),
            devpassword: "pw".into(),
            softname: "unslot".into(),
            ssid: None,
            sspassword: None,
            region: None,
        }
    }

    #[test]
    fn studio_says_why_every_source_came_back_empty() {
        assert_eq!(
            studio_problems(&mut Down, Some(&login()), "Down Game"),
            [
                "ScreenScraper failed: The art servers could not be reached",
                "libretro failed: The art servers could not be reached",
            ]
        );
        assert_eq!(
            studio_problems(&mut SimFetch, None, "Nobody Knows"),
            [
                "libretro has no logo or box art for this game",
                "No ScreenScraper login set up",
            ]
        );
        assert_eq!(
            studio_problems(&mut SimFetch, Some(&login()), "Nobody Knows Either"),
            [
                "ScreenScraper has no art for this game",
                "libretro has no logo or box art for this game",
            ]
        );
    }

    #[test]
    fn studio_finding_art_reports_no_problems() {
        assert!(studio_problems(&mut SimFetch, None, "Pretend Game (USA)").is_empty());
    }

    #[test]
    fn a_crc_finds_its_game_however_the_file_is_named() {
        let dat = parse_dat(DAT);
        assert_eq!(
            dat.names_for(Some(0x4881_F3F8), "emerald hack final")[0],
            "Pokemon - Emerald Version (Japan)"
        );
    }

    #[test]
    fn a_name_finds_a_game_whose_crc_is_unknown_best_release_first() {
        let dat = parse_dat(DAT);
        let names = dat.names_for(Some(0x1234_5678), "pokemon_emerald_version");
        assert_eq!(
            names,
            [
                "Pokemon - Emerald Version (USA, Europe)",
                "Pokemon - Emerald Version (Japan)",
                "Pokemon - Emerald Version (USA) (Beta)",
            ]
        );
        assert_eq!(
            dat.names_for(None, "Pokemon - Emerald Version (Japan)")[0],
            "Pokemon - Emerald Version (Japan)",
            "an exact file name did not come first"
        );
    }

    #[test]
    fn thumbnails_are_named_and_addressed_as_libretro_has_them() {
        assert_eq!(
            thumbnail_name("Lilo & Stitch: Trouble?"),
            "Lilo _ Stitch_ Trouble_"
        );
        assert_eq!(
            thumb_url("Nintendo - Game Boy", "Named_Logos", "Tetris (World) (Rev 1)"),
            "https://thumbnails.libretro.com/Nintendo%20-%20Game%20Boy/Named_Logos/Tetris%20%28World%29%20%28Rev%201%29.png"
        );
        assert!(dat_url("Sony - PlayStation").contains("/redump/Sony%20-%20PlayStation.dat"));
        assert!(dat_url("Atari - Lynx").contains("/no-intro/"));
        assert!(dat_url("Sega - Dreamcast").contains("/redump/Sega%20-%20Dreamcast.dat"));
        assert!(dat_url("DOS").ends_with("/master/dat/DOS.dat"));
        assert!(dat_url("FBNeo - Arcade Games")
            .ends_with("/metadat/fbneo-split/FBNeo%20-%20Arcade%20Games.dat"));
    }

    #[test]
    fn a_colour_rom_looks_in_the_colour_set_first() {
        assert_eq!(
            source(Platform::WonderSwan, Path::new("a.wsc")),
            (vec!["Bandai - WonderSwan Color", "Bandai - WonderSwan"], 46)
        );
        assert_eq!(source(Platform::WonderSwan, Path::new("a.ws")).1, 45);
        assert_eq!(source(Platform::NeoGeoPocket, Path::new("a.ngc")).1, 82);
    }

    #[test]
    fn screenscraper_is_asked_the_way_es_de_asks() {
        let login = SsLogin {
            devid: "dev".into(),
            devpassword: "pw".into(),
            softname: "unslot".into(),
            ssid: Some("me".into()),
            sspassword: Some("s3cret&".into()),
            region: None,
        };
        let url = ss_url(&login, 12, Some(0x1F1C_08FB), 16777216, "Emerald (USA).gba");
        assert!(url.starts_with(SS_API));
        for part in [
            "systemeid=12",
            "crc=1F1C08FB",
            "romtaille=16777216",
            "romnom=Emerald%20%28USA%29.gba",
            "romtype=rom",
            "ssid=me",
            "sspassword=s3cret%26",
            "softname=unslot",
        ] {
            assert!(url.contains(part), "{part} missing from {url}");
        }
    }

    #[test]
    fn screenscraper_media_prefers_the_worlds_then_the_usas() {
        let answer = r#"{"response":{"jeu":{"medias":[
            {"type":"box-2D","parent":"jeu","url":"https:\/\/ss\/box-jp.png","region":"jp","format":"png"},
            {"type":"wheel","parent":"jeu","url":"https:\/\/ss\/wheel-us.png","region":"us","format":"png"},
            {"type":"wheel","parent":"jeu","url":"https:\/\/ss\/wheel-wor.png","region":"wor","format":"png"}
        ]}}}"#;
        assert_eq!(
            ss_media(answer, "wheel").as_deref(),
            Some("https://ss/wheel-wor.png")
        );
        assert_eq!(
            ss_media(answer, "box-2D").as_deref(),
            Some("https://ss/box-jp.png")
        );
        assert_eq!(ss_media(answer, "screenmarquee"), None);
    }

    #[test]
    fn screenscraper_media_prioritizes_configured_region_before_default_fallback() {
        let answer = r#"{"response":{"jeu":{"medias":[
            {"type":"support-2D","parent":"jeu","url":"https:\/\/ss\/cart-us.png","region":"us","format":"png"},
            {"type":"support-2D","parent":"jeu","url":"https:\/\/ss\/cart-de.png","region":"de","format":"png"},
            {"type":"support-2D","parent":"jeu","url":"https:\/\/ss\/cart-wor.png","region":"wor","format":"png"},
            {"type":"wheel","parent":"jeu","url":"https:\/\/ss\/wheel-eu.png","region":"eu","format":"png"},
            {"type":"wheel","parent":"jeu","url":"https:\/\/ss\/wheel-us.png","region":"us","format":"png"}
        ]}}}"#;
        // Configured region wins over default wor/us priority, case-insensitively.
        assert_eq!(
            ss_media_for(answer, "support-2D", Some("DE")).as_deref(),
            Some("https://ss/cart-de.png")
        );
        // Falls back to the default priority when the preferred region is missing.
        assert_eq!(
            ss_media_for(answer, "wheel", Some("de")).as_deref(),
            Some("https://ss/wheel-us.png")
        );
        // Supports a comma-separated preference list before the default fallback.
        assert_eq!(
            ss_media_for(answer, "wheel", Some("de, eu")).as_deref(),
            Some("https://ss/wheel-eu.png")
        );
        // Unset keeps default priority unchanged.
        assert_eq!(
            ss_media_for(answer, "support-2D", None).as_deref(),
            Some("https://ss/cart-wor.png")
        );
    }

    #[test]
    fn screenscraper_region_is_read_from_conf_and_kept_across_login_saves() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("Config")).unwrap();
        std::fs::write(
            d.path().join(SS_CONF),
            "devid=d\ndevpassword=p\nregion=de\n",
        )
        .unwrap();
        save_ss_login(d.path(), "me", "pw").unwrap();
        let login = read_ss_conf(d.path()).unwrap();
        assert_eq!(login.region.as_deref(), Some("de"));
        let text = std::fs::read_to_string(d.path().join(SS_CONF)).unwrap();
        assert!(text.contains("region=de"), "{text}");
    }

    #[test]
    fn a_built_in_developer_id_serves_when_the_card_has_none() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read_conf_with(d.path(), None), None);
        let login = read_conf_with(d.path(), Some(("unslot", "secret"))).unwrap();
        assert_eq!((login.devid.as_str(), login.ssid), ("unslot", None));
        std::fs::create_dir_all(d.path().join("Config")).unwrap();
        std::fs::write(d.path().join(SS_CONF), "devid=mine\ndevpassword=p\n").unwrap();
        let login = read_conf_with(d.path(), Some(("unslot", "secret"))).unwrap();
        assert_eq!(
            login.devid, "mine",
            "the card's own developer id did not win"
        );
    }

    #[test]
    fn a_login_saved_on_the_device_keeps_the_rest_of_the_file() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("Config")).unwrap();
        std::fs::write(
            d.path().join(SS_CONF),
            "# mine\ndevid=d\ndevpassword=p\nssid=old\nsspassword=x\n",
        )
        .unwrap();
        save_ss_login(d.path(), "me", "pa=ss word").unwrap();
        let login = read_ss_conf(d.path()).unwrap();
        assert_eq!(login.devid, "d");
        assert_eq!(login.ssid.as_deref(), Some("me"));
        assert_eq!(login.sspassword.as_deref(), Some("pa=ss word"));
        assert_eq!(ss_state(d.path()), SsState::On(Some("me".into())));
        save_ss_login(d.path(), "", "").unwrap();
        assert_eq!(
            ss_state(d.path()),
            SsState::On(None),
            "signing out kept the login"
        );
        let text = std::fs::read_to_string(d.path().join(SS_CONF)).unwrap();
        assert!(
            text.contains("# mine") && text.contains("devid=d"),
            "{text}"
        );
    }

    #[test]
    fn a_login_with_no_developer_id_says_so() {
        let d = tempfile::tempdir().unwrap();
        save_ss_login(d.path(), "me", "pw").unwrap();
        if built_dev().is_none() {
            assert_eq!(ss_state(d.path()), SsState::NoDevId("me".into()));
        }
    }

    #[test]
    fn screenscraper_stays_off_without_a_developer_id() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(read_conf_with(d.path(), None), None);
        std::fs::create_dir_all(d.path().join("Config")).unwrap();
        std::fs::write(d.path().join(SS_CONF), "# mine\nssid=me\nsspassword=pw\n").unwrap();
        assert_eq!(
            read_conf_with(d.path(), None),
            None,
            "a player login alone is not enough"
        );
        std::fs::write(
            d.path().join(SS_CONF),
            "devid=d\ndevpassword=p\nssid=me\nsspassword=pw\n",
        )
        .unwrap();
        let login = read_ss_conf(d.path()).unwrap();
        assert_eq!(
            (login.softname.as_str(), login.ssid.as_deref()),
            ("unslot", Some("me"))
        );
    }

    #[test]
    fn a_game_the_database_knows_gets_a_label_on_the_card() {
        let d = tempfile::tempdir().unwrap();
        let games = d.path().join("Games/GBA");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::write(games.join("whatever.gba"), [0u8; 8]).unwrap();
        std::fs::write(games.join("unknown.gba"), [1u8; 8]).unwrap();
        let carts = slot_store::scan(d.path()).unwrap();
        let s = Scraper::spawn(Box::new(SimFetch), d.path());
        s.fetch(carts);
        let start = std::time::Instant::now();
        let v = loop {
            let v = s.view();
            if (!v.running && v.done == 2) || start.elapsed().as_secs() > 10 {
                break v;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(v.made, [(Platform::Gba, "whatever".to_string())]);
        assert_eq!(v.missed, 1);
        let label = d.path().join("Labels/GBA/whatever.png");
        assert!(std::fs::read(&label).unwrap().starts_with(b"\x89PNG"));
        assert!(
            d.path()
                .join(CACHE)
                .join("Nintendo - Game Boy Advance.dat")
                .exists(),
            "the database was not kept"
        );
    }

    #[test]
    fn a_game_screenscraper_turns_away_is_skipped_and_the_run_goes_on() {
        /// SimFetch, but ScreenScraper answers every call with a flat refusal.
        struct BadSs(SimFetch);
        impl Fetch for BadSs {
            fn get(&mut self, url: &str) -> Result<Option<Vec<u8>>, String> {
                if url.starts_with(SS_API) {
                    return Err("The art server answered 403".into());
                }
                self.0.get(url)
            }
        }
        let d = tempfile::tempdir().unwrap();
        let games = d.path().join("Games/GBA");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::write(games.join("whatever.gba"), [0u8; 8]).unwrap();
        std::fs::write(games.join("unknown.gba"), [1u8; 8]).unwrap();
        std::fs::create_dir_all(d.path().join("Config")).unwrap();
        std::fs::write(d.path().join(SS_CONF), "devid=d\ndevpassword=p\n").unwrap();
        let carts = slot_store::scan(d.path()).unwrap();
        let s = Scraper::spawn(Box::new(BadSs(SimFetch)), d.path());
        s.fetch(carts);
        let start = std::time::Instant::now();
        let v = loop {
            let v = s.view();
            if (!v.running && v.done == 2) || start.elapsed().as_secs() > 10 {
                break v;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        };
        assert_eq!(v.done, 2, "a refusal stopped the run: {v:?}");
        assert!(v.error.is_none(), "{:?}", v.error);
        assert_eq!(v.made, [(Platform::Gba, "whatever".to_string())]);
        assert_eq!(
            v.skipped, 1,
            "the game with no art to fall back on was not passed over"
        );
        assert_eq!(v.missed, 0, "a skipped game was counted as missed");
        assert!(d.path().join("Labels/GBA/whatever.png").exists());
    }

    #[test]
    fn a_real_label_and_a_render_of_the_cart_come_before_the_logo() {
        /// SimFetch, with ScreenScraper knowing every game's label scan and cart render.
        struct PhysicalSs(SimFetch);
        impl Fetch for PhysicalSs {
            fn get(&mut self, url: &str) -> Result<Option<Vec<u8>>, String> {
                if url.starts_with(SS_API) {
                    let media = |kind: &str| {
                        format!(r#"{{"type":"{kind}","region":"us","url":"https://ss/{kind}"}}"#)
                    };
                    let kinds = ["support-texture", "support-2D"].map(media).join(",");
                    return Ok(Some(format!(r#"{{"medias":[{kinds}]}}"#).into_bytes()));
                }
                match url.strip_prefix("https://ss/") {
                    Some("support-texture") => Ok(Some(sim_png(16, 16, [10, 20, 240, 255]))),
                    // Clear all round: a cutout of the cart.
                    Some("support-2D") => {
                        let mut img = vec![0u8; 24 * 24 * 4];
                        for y in 4..20 {
                            for x in 4..20 {
                                img[(y * 24 + x) * 4..][..4].copy_from_slice(&[0, 200, 0, 255]);
                            }
                        }
                        Ok(Some(encode_rgba(&img, 24, 24)))
                    }
                    _ => self.0.get(url),
                }
            }
        }
        fn encode_rgba(rgba: &[u8], w: u32, h: u32) -> Vec<u8> {
            let mut out = Vec::new();
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(png::ColorType::Rgba);
            enc.set_depth(png::BitDepth::Eight);
            enc.write_header().unwrap().write_image_data(rgba).unwrap();
            out
        }
        let d = tempfile::tempdir().unwrap();
        let games = d.path().join("Games/GBA");
        std::fs::create_dir_all(&games).unwrap();
        std::fs::write(games.join("whatever.gba"), [0u8; 8]).unwrap();
        std::fs::create_dir_all(d.path().join("Config")).unwrap();
        std::fs::write(d.path().join(SS_CONF), "devid=d\ndevpassword=p\n").unwrap();
        let carts = slot_store::scan(d.path()).unwrap();
        let s = Scraper::spawn(Box::new(PhysicalSs(SimFetch)), d.path());
        s.fetch(carts);
        let start = std::time::Instant::now();
        while (s.view().running || s.view().done < 1) && start.elapsed().as_secs() < 10 {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert_eq!(s.view().made, [(Platform::Gba, "whatever".to_string())]);
        let cart = &slot_store::scan(d.path()).unwrap()[0];
        let (w, h) = slot_ui::label_size(cart);
        let label = slot_ui::cover(cart.label.as_deref().unwrap(), w, h).unwrap();
        assert_eq!(
            label[..4],
            [10, 20, 240, 255],
            "the label is not the scan of the real one"
        );
        let render = slot_ui::render_of(cart).expect("the render was not kept");
        assert!(slot_ui::is_cutout(&std::fs::read(render).unwrap()));
    }

    #[test]
    fn an_arcade_game_is_not_asked_for_a_picture_of_its_board() {
        /// ScreenScraper with every kind of media, noting what was asked of it.
        struct Asked(Vec<String>);
        impl Fetch for Asked {
            fn get(&mut self, url: &str) -> Result<Option<Vec<u8>>, String> {
                self.0.push(url.to_string());
                let kinds = ["support-texture", "support-2D"]
                    .map(|k| format!(r#"{{"type":"{k}","region":"us","url":"https://ss/{k}"}}"#))
                    .join(",");
                Ok(Some(format!(r#"{{"medias":[{kinds}]}}"#).into_bytes()))
            }
        }
        let login = SsLogin {
            devid: "d".into(),
            devpassword: "p".into(),
            softname: "unslot".into(),
            ssid: None,
            sspassword: None,
            region: None,
        };
        for (platform, asked) in [(Platform::Snes, true), (Platform::Arcade, false)] {
            let mut fetch = Asked(Vec::new());
            let with_render = slot_ui::has_real_media(platform);
            ss_art(&mut fetch, &login, 1, None, 0, "game.zip", with_render).unwrap();
            let got = fetch.0.iter().any(|u| u == "https://ss/support-2D");
            assert_eq!(got, asked, "{platform:?}");
        }
    }
}
