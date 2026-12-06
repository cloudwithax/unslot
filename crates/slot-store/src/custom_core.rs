//! Persistence for user-installed external libretro cores (`Cores/custom.tsv`) and
//! unified lookup of built-in + custom core selections per game / per system.

use std::path::Path;

use crate::{atomic_write, ini, Core, Platform, CORES_DIR, SELECTED_CORE_FILE, SYSTEM_CORE_FILE};

/// Registry of third-party libretro cores installed via GitHub or Upload, kept outside
/// `System/` so OS updates preserve them.
pub const CUSTOM_CORES_FILE: &str = "Cores/custom.tsv";

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct CustomCore {
    /// Core stem without `_libretro`, lowercase ASCII/digits/underscore/hyphen.
    pub id: String,
    /// Human-readable display name (from `.info` `corename` or filename).
    pub name: String,
    /// Library filename inside `Cores/`, e.g. `sameboy_libretro.so`.
    pub file: String,
    /// Systems this core is assigned to.
    pub platforms: Vec<Platform>,
    /// Optional GitHub `owner/repo` source for provenance & updates.
    pub repo: Option<String>,
    /// Optional release tag, e.g. `v2.1.1`.
    pub tag: Option<String>,
    /// SHA-256 hex digest of the installed `.so`.
    pub sha256: String,
}

impl CustomCore {
    pub fn installed(&self, root: &Path) -> bool {
        root.join(CORES_DIR).join(&self.file).is_file()
    }

    pub fn runs(&self, platform: Platform) -> bool {
        self.platforms.contains(&platform)
    }
}

/// A selected core choice for a game or system: either a built-in `Core` or a custom core ID.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CoreChoice {
    Builtin(Core),
    Custom(CustomCore),
}

impl CoreChoice {
    pub fn id(&self) -> &str {
        match self {
            CoreChoice::Builtin(c) => c.as_str(),
            CoreChoice::Custom(c) => &c.id,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            CoreChoice::Builtin(c) => c.text(),
            CoreChoice::Custom(c) => &c.name,
        }
    }

    pub fn builtin(&self) -> Option<Core> {
        match self {
            CoreChoice::Builtin(c) => Some(*c),
            CoreChoice::Custom(_) => None,
        }
    }

    pub fn custom(&self) -> Option<&CustomCore> {
        match self {
            CoreChoice::Builtin(_) => None,
            CoreChoice::Custom(c) => Some(c),
        }
    }

    pub fn installed(&self, root: &Path) -> bool {
        match self {
            CoreChoice::Builtin(c) => c.installed(root),
            CoreChoice::Custom(c) => c.installed(root),
        }
    }
}

pub fn read_custom_cores(root: &Path) -> Vec<CustomCore> {
    let Ok(text) = std::fs::read_to_string(root.join(CUSTOM_CORES_FILE)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        if cols.len() < 4 {
            continue;
        }
        let id = cols[0].trim().to_string();
        let name = cols[1].trim().to_string();
        let file = cols[2].trim().to_string();
        if id.is_empty() || file.is_empty() || file.contains('/') || file.contains('\\') {
            continue;
        }
        let platforms: Vec<Platform> = cols[3]
            .split(',')
            .filter_map(|k| Platform::from_key(k.trim()))
            .collect();
        let repo = cols
            .get(4)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let tag = cols
            .get(5)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        let sha256 = cols
            .get(6)
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        out.push(CustomCore {
            id,
            name: if name.is_empty() {
                cols[0].trim().to_string()
            } else {
                name
            },
            file,
            platforms,
            repo,
            tag,
            sha256,
        });
    }
    out
}

pub fn write_custom_cores(root: &Path, cores: &[CustomCore]) -> std::io::Result<()> {
    let mut text = String::from("# id\tname\tfile\tplatforms\trepo\ttag\tsha256\n");
    for c in cores {
        let plats: Vec<String> = c.platforms.iter().map(|p| p.key()).collect();
        let clean = |s: &str| s.replace(['\t', '\n', '\r'], " ");
        text.push_str(&format!(
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
            clean(&c.id),
            clean(&c.name),
            clean(&c.file),
            plats.join(","),
            c.repo.as_deref().map(clean).unwrap_or_default(),
            c.tag.as_deref().map(clean).unwrap_or_default(),
            clean(&c.sha256),
        ));
    }
    let path = root.join(CUSTOM_CORES_FILE);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    atomic_write(&path, text.as_bytes())
}

pub fn upsert_custom_core(root: &Path, core: CustomCore) -> std::io::Result<()> {
    let mut list = read_custom_cores(root);
    if let Some(slot) = list.iter_mut().find(|c| c.id == core.id) {
        *slot = core;
    } else {
        list.push(core);
    }
    write_custom_cores(root, &list)
}

pub fn remove_custom_core(root: &Path, id: &str) -> std::io::Result<Option<CustomCore>> {
    let mut list = read_custom_cores(root);
    let Some(pos) = list.iter().position(|c| c.id == id) else {
        return Ok(None);
    };
    let removed = list.remove(pos);
    let _ = std::fs::remove_file(root.join(CORES_DIR).join(&removed.file));
    write_custom_cores(root, &list)?;
    Ok(Some(removed))
}

pub fn custom_cores_for_platform(root: &Path, platform: Platform) -> Vec<CustomCore> {
    read_custom_cores(root)
        .into_iter()
        .filter(|c| c.runs(platform) && c.installed(root))
        .collect()
}

pub fn all_cores_for_platform(root: &Path, platform: Platform) -> Vec<CoreChoice> {
    let mut out: Vec<CoreChoice> = platform
        .spec()
        .cores
        .iter()
        .copied()
        .map(CoreChoice::Builtin)
        .collect();
    for c in custom_cores_for_platform(root, platform) {
        // Avoid duplicating a built-in core if someone also installed the same stem.
        if out.iter().any(|b| b.id().eq_ignore_ascii_case(&c.id)) {
            continue;
        }
        out.push(CoreChoice::Custom(c));
    }
    out
}

fn resolve_id(root: &Path, raw: &str, platform: Platform) -> Option<CoreChoice> {
    if let Some(core) = Core::parse(raw) {
        if core.runs(platform) && core.installed(root) {
            return Some(CoreChoice::Builtin(core));
        }
    }
    custom_cores_for_platform(root, platform)
        .into_iter()
        .find(|c| c.id.eq_ignore_ascii_case(raw.trim()))
        .map(CoreChoice::Custom)
}

pub fn core_choice_for_system(root: &Path, platform: Platform) -> CoreChoice {
    ini::value(root, SYSTEM_CORE_FILE, &platform.key())
        .as_deref()
        .and_then(|s| resolve_id(root, s, platform))
        .unwrap_or_else(|| CoreChoice::Builtin(Core::default_for(platform)))
}

pub fn core_choice_for_platform(root: &Path, stem: &str, platform: Platform) -> CoreChoice {
    ini::value(root, SELECTED_CORE_FILE, stem)
        .as_deref()
        .and_then(|s| resolve_id(root, s, platform))
        .unwrap_or_else(|| core_choice_for_system(root, platform))
}

pub fn write_game_core_id(
    root: &Path,
    stem: &str,
    platform: Platform,
    core_id: &str,
) -> std::io::Result<()> {
    if core_choice_for_system(root, platform)
        .id()
        .eq_ignore_ascii_case(core_id)
    {
        ini::remove(root, SELECTED_CORE_FILE, stem)
    } else {
        ini::write(root, SELECTED_CORE_FILE, stem, core_id)
    }
}

pub fn write_system_core_id(root: &Path, platform: Platform, core_id: &str) -> std::io::Result<()> {
    ini::write(root, SYSTEM_CORE_FILE, &platform.key(), core_id)
}
