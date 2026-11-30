use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::gba::title_code;
use crate::platform::{Header, Platform};

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cart {
    pub platform: Platform,
    pub stem: String,
    pub rom: PathBuf,
    pub label: Option<PathBuf>,
    pub title: String,
    pub code: String,
    pub shell: Option<crate::ShellChoice>,
}

impl Cart {
    /// What the shelf calls the game: an arcade set's game, else the file's name, without the
    /// `.p8` of a PICO-8 cart saved as a picture.
    pub fn shelf_name(&self) -> &str {
        match self.platform.spec().header {
            Header::Arcade if !self.title.is_empty() => &self.title,
            _ if self.platform == Platform::Pico8 => {
                self.stem.strip_suffix(".p8").unwrap_or(&self.stem)
            }
            _ => &self.stem,
        }
    }

    pub fn read_header(&mut self) {
        match self.platform.spec().header {
            Header::Gba => {
                if let Some((title, code)) = title_code(&self.rom) {
                    self.title = title;
                    self.code = code;
                }
            }
            Header::Gb => {
                if let Some(title) = crate::gb::title(&self.rom) {
                    self.title = title;
                }
            }
            Header::Arcade => {
                if let Some(name) = crate::arcade::name(&self.stem) {
                    self.title = name.to_string();
                }
            }
            Header::None => {}
        }
    }
}

#[derive(Debug)]
pub enum StoreError {
    Io(std::io::Error),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::Io(e) => write!(f, "io: {e}"),
        }
    }
}

impl std::error::Error for StoreError {}

impl From<std::io::Error> for StoreError {
    fn from(e: std::io::Error) -> Self {
        StoreError::Io(e)
    }
}

pub fn scan(root: &Path) -> Result<Vec<Cart>, StoreError> {
    let read = |file: &str| std::fs::read_to_string(root.join(file)).unwrap_or_default();
    let shells = crate::cart_shell::layered(
        &read(crate::CART_SHELL_FILE),
        &read(crate::LABELS_SHELL_FILE),
    );
    let mut carts = Vec::new();
    for platform in Platform::ALL {
        let dir = root.join("Games").join(platform.dir_name());
        let entries = match std::fs::read_dir(&dir) {
            Ok(d) => d,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => {
                eprintln!("slot: scan: {}: {e}", dir.display());
                continue;
            }
        };
        let labels_dir = root.join("Labels").join(platform.dir_name());
        let labels = listing(&labels_dir);
        let first = carts.len();
        for entry in entries {
            let Ok(entry) = entry else {
                continue;
            };
            let rom = entry.path();
            let arcade = platform.spec().header == Header::Arcade;
            // A disc set kept in its own folder, as Redump's are, is the disc named after the
            // folder. Not for arcade, where a folder beside a romset holds that romset's disks.
            let rom = match !arcade && !is_hidden(&rom) && is_dir(&entry) {
                true => match disc_in(&rom, platform) {
                    Some(disc) => disc,
                    None => continue,
                },
                false
                    if is_hidden(&rom)
                        || is_sync_conflict(&rom)
                        || !platform.accepts(&rom)
                        || !is_file(&entry) =>
                {
                    continue
                }
                false => rom,
            };
            let Some(stem) = rom.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            if arcade && crate::arcade::is_bios(stem) {
                continue;
            }
            let label = labels
                .get(&format!("{stem}.png").to_lowercase())
                .map(|name| labels_dir.join(name));
            carts.push(Cart {
                platform,
                stem: stem.to_string(),
                title: String::new(),
                code: String::new(),
                shell: shells.get(&crate::cart_shell::key(stem)).copied(),
                label,
                rom,
            });
            if arcade {
                // A table lookup, cheap enough for every game at boot, unlike reading a ROM.
                carts.last_mut().map(Cart::read_header);
            }
        }
        let listed = in_playlists(&carts[first..]);
        let mut at = first;
        carts.retain(|c| {
            at += 1;
            at <= first || !listed.contains(&c.rom)
        });
    }
    carts.sort_by(|a, b| {
        (a.platform as u8, sort_key(a.shelf_name()))
            .cmp(&(b.platform as u8, sort_key(b.shelf_name())))
    });
    Ok(carts)
}

/// The discs the shelf's `.m3u` playlists name. A multi-disc game is shown once, as its playlist,
/// not once a disc.
fn in_playlists(carts: &[Cart]) -> Vec<PathBuf> {
    carts
        .iter()
        .filter(|c| {
            c.rom
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("m3u"))
        })
        .flat_map(|c| {
            let dir = c.rom.parent().map(Path::to_path_buf).unwrap_or_default();
            std::fs::read_to_string(&c.rom)
                .unwrap_or_default()
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with('#'))
                .map(|l| dir.join(l))
                .collect::<Vec<_>>()
        })
        .collect()
}

pub fn listing(dir: &Path) -> HashMap<String, String> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return HashMap::new();
    };
    entries
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|name| !name.starts_with('.'))
        .map(|name| (name.to_lowercase(), name))
        .collect()
}

fn is_dir(entry: &std::fs::DirEntry) -> bool {
    match entry.file_type() {
        Ok(t) if t.is_symlink() => entry.path().is_dir(),
        Ok(t) => t.is_dir(),
        Err(_) => false,
    }
}

/// The disc in `dir` named after it, in the order the platform lists its extensions.
fn disc_in(dir: &Path, platform: Platform) -> Option<PathBuf> {
    let name = dir.file_name()?.to_str()?;
    platform
        .extensions()
        .iter()
        .map(|ext| dir.join(format!("{name}.{ext}")))
        .find(|p| p.is_file())
}

fn is_file(entry: &std::fs::DirEntry) -> bool {
    match entry.file_type() {
        Ok(t) if t.is_symlink() => entry.path().is_file(),
        Ok(t) => t.is_file(),
        Err(_) => false,
    }
}

pub fn sort_key(stem: &str) -> (u8, String) {
    (group_of(stem), stem.to_uppercase())
}

fn group_of(stem: &str) -> u8 {
    match stem.chars().find(|c| !c.is_whitespace()) {
        Some(c) if c.is_ascii_digit() => 0,
        Some(c) if c.is_ascii_alphabetic() => 1,
        _ => 2,
    }
}

/// The shelf bucket for `stem`: `'A'..='Z'` for ASCII letters, `'#'` for digits, symbols and
/// non-Latin scripts so the letter picker never exceeds 27 entries or asks the font for glyphs
/// it does not carry.
pub fn initial(stem: &str) -> char {
    match stem.chars().find(|c| !c.is_whitespace()) {
        Some(c) if c.is_ascii_alphabetic() => c.to_ascii_uppercase(),
        _ => '#',
    }
}

/// Syncthing's copy of a file two devices changed at once, `name.sync-conflict-<when>-<who>.ext`:
/// the same game again, not another one.
fn is_sync_conflict(p: &Path) -> bool {
    p.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.contains(".sync-conflict-"))
}

pub fn is_hidden(p: &Path) -> bool {
    p.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.starts_with('.'))
}
