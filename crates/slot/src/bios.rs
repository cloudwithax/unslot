//! Which BIOS files the card has for each system, for the BIOS page. The files a system cannot
//! start without are the ones its spec lists, which a launch checks; a few more are named here
//! that a core only uses if it finds them.

use std::path::Path;

use slot_store::Platform;

use crate::root::{bios_dir, bios_file, has_real_bios};

/// BIOS files a core uses when they are there and plays without.
const OPTIONAL: &[(Platform, &str)] = &[
    (Platform::Gba, "gba_bios.bin"),
    (Platform::Atari7800, "7800 BIOS (U).rom"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State {
    Present,
    /// A file by the right name that cannot be the BIOS: empty, or not a real GBA BIOS.
    Wrong,
    Missing,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Entry {
    pub platform: Platform,
    /// The file that is there, or else the first of the names that would do.
    pub name: String,
    /// How many other names would do as well.
    pub others: usize,
    pub required: bool,
    pub state: State,
}

/// Every BIOS file a platform uses, in its spec's order and then the optional ones.
pub fn check(root: &Path, platform: Platform) -> Vec<Entry> {
    let required = platform.spec().bios.iter().map(|e| (*e, true));
    let optional = OPTIONAL
        .iter()
        .filter(|(p, _)| *p == platform)
        .map(|(_, e)| (*e, false));
    required
        .chain(optional)
        .map(|(entry, required)| {
            let names = entry.split('|').count();
            let found = bios_file(root, platform, entry);
            let shown = found.as_deref().and_then(Path::file_name).map_or_else(
                || entry.split('|').next().unwrap_or(entry),
                |n| n.to_str().unwrap_or(entry),
            );
            let state = match &found {
                None => State::Missing,
                Some(path) if !looks_right(root, path) => State::Wrong,
                Some(_) => State::Present,
            };
            Entry {
                platform,
                name: file_part(shown).to_string(),
                others: names - 1,
                required,
                state,
            }
        })
        .collect()
}

/// The entries of each of `platforms` that has any.
pub fn report(root: &Path, platforms: &[Platform]) -> Vec<Entry> {
    platforms.iter().flat_map(|p| check(root, *p)).collect()
}

fn file_part(name: &str) -> &str {
    let name = name.strip_prefix('@').unwrap_or(name);
    name.rsplit('/').next().unwrap_or(name)
}

/// Whether a file by a BIOS's name could be it, without reading the whole of a large one.
fn looks_right(root: &Path, path: &Path) -> bool {
    if path == bios_dir(root).join("gba_bios.bin") {
        return has_real_bios(root);
    }
    path.metadata().is_ok_and(|m| m.len() > 0)
}
