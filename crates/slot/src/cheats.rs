use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use slot_store::Platform;

/// Where a game's cheat files go: `Cheats/<SYSTEM>/<game>.cht`, RetroArch's own format.
pub const DIR: &str = "Cheats";

/// Which cheats a game has on, kept in Config, which an update leaves alone, as
/// `<SYSTEM>/<game>.txt`: one cheat's number to a line.
pub const STATE_DIR: &str = "Config/Cheats";

/// One cheat of a game's `.cht` file.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Cheat {
    pub desc: String,
    pub code: String,
    pub enabled: bool,
}

/// The cheats a `.cht` file holds, in the order the file numbers them. A cheat with no code, as
/// a RetroArch memory cheat is (an address and a handler), is left out: only the core's own
/// codes can be given to it. A cheat with no description is named by its number.
pub fn parse(text: &str) -> Vec<Cheat> {
    #[derive(Default)]
    struct Raw {
        desc: Option<String>,
        code: Option<String>,
        enable: Option<bool>,
    }
    let mut raws: BTreeMap<usize, Raw> = BTreeMap::new();
    for line in text.lines() {
        let line = line.trim();
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let Some(rest) = key.trim().strip_prefix("cheat") else {
            continue;
        };
        let Some((n, field)) = rest.split_once('_') else {
            continue;
        };
        let Ok(n) = n.parse::<usize>() else {
            continue;
        };
        let value = unquote(value.trim());
        let raw = raws.entry(n).or_default();
        match field {
            "desc" => raw.desc = Some(value.to_string()),
            "code" => raw.code = Some(value.to_string()),
            "enable" => raw.enable = Some(matches!(value, "true" | "1")),
            _ => {}
        }
    }
    raws.into_iter()
        .filter_map(|(n, raw)| {
            let code = raw.code.filter(|c| !c.trim().is_empty())?;
            Some(Cheat {
                desc: raw
                    .desc
                    .filter(|d| !d.trim().is_empty())
                    .unwrap_or_else(|| format!("Cheat {}", n + 1)),
                code,
                enabled: raw.enable.unwrap_or(false),
            })
        })
        .collect()
}

/// A value without the quotes around it, if it has them.
fn unquote(v: &str) -> &str {
    match v.strip_prefix('"') {
        Some(inner) => inner.split_once('"').map_or(inner, |(v, _)| v),
        None => v,
    }
}

/// A file name as the loose match sees it: no tags in brackets, and only letters and digits, in
/// lower case, so "Chrono Trigger (USA)" and "Chrono Trigger (Europe) (Rev 1)" are one name.
fn loose(name: &str) -> String {
    let mut out = String::new();
    let mut depth = 0u32;
    for c in name.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            c if depth == 0 && c.is_alphanumeric() => out.extend(c.to_lowercase()),
            _ => {}
        }
    }
    out
}

/// The game's cheat file: `<game>.cht` in its system's folder, else the first there that has
/// the same name with its tags left out.
pub fn find(root: &Path, platform: Platform, stem: &str) -> Option<PathBuf> {
    let dir = root.join(DIR).join(platform.dir_name());
    let exact = dir.join(format!("{stem}.cht"));
    if exact.is_file() {
        return Some(exact);
    }
    let want = loose(stem);
    if want.is_empty() {
        return None;
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("cht"))
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| loose(s) == want)
        })
        .collect();
    files.sort();
    files.into_iter().next()
}

fn state_path(root: &Path, platform: Platform, stem: &str) -> PathBuf {
    root.join(STATE_DIR)
        .join(platform.dir_name())
        .join(format!("{stem}.txt"))
}

/// Which cheats were left on, by their place in the file, if the game has had a choice made.
pub fn read_enabled(root: &Path, platform: Platform, stem: &str) -> Option<Vec<usize>> {
    let text = std::fs::read_to_string(state_path(root, platform, stem)).ok()?;
    Some(text.lines().filter_map(|l| l.trim().parse().ok()).collect())
}

/// Keeps which of `cheats` are on.
pub fn write_enabled(root: &Path, platform: Platform, stem: &str, cheats: &[Cheat]) {
    let path = state_path(root, platform, stem);
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let text: String = cheats
        .iter()
        .enumerate()
        .filter(|(_, c)| c.enabled)
        .map(|(i, _)| format!("{i}\n"))
        .collect();
    if let Err(e) = slot_store::atomic_write(&path, text.as_bytes()) {
        eprintln!("slot: cheats: {}: {e}", path.display());
    }
}

/// The game's cheats, each on as it was left, or as its file has it if the player has not
/// chosen yet. Empty for a game with no cheat file.
pub fn load(root: &Path, platform: Platform, stem: &str) -> Vec<Cheat> {
    let Some(text) = find(root, platform, stem).and_then(|p| std::fs::read_to_string(p).ok())
    else {
        return Vec::new();
    };
    let mut cheats = parse(&text);
    if let Some(on) = read_enabled(root, platform, stem) {
        for (i, c) in cheats.iter_mut().enumerate() {
            c.enabled = on.contains(&i);
        }
    }
    cheats
}

/// What the core is given: each cheat's state and code.
pub fn for_core(cheats: &[Cheat]) -> Vec<(bool, String)> {
    cheats.iter().map(|c| (c.enabled, c.code.clone())).collect()
}
