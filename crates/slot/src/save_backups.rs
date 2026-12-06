//! Old copies of a game's save. As a game starts, its save is copied into a hidden `.backups`
//! folder beside it, so a save that was corrupted, or replaced by a bad sync, can be gone back
//! from. Only the saves unslot itself reads and writes (`Saves/<SYSTEM>/<game>.sav` or `.srm`)
//! are kept; DraStic's, PPSSPP's and the standalone emulators' own saves are not.

use std::path::{Path, PathBuf};

use slot_input::{Action, Btn};
use slot_store::{atomic_write, format_stamp, parse_stamp, Core, Platform, StateRing};
use slot_ui::{ButtonLegend, Legend, ListPage, ListRow};

use crate::persist;

/// The hidden folder under a system's saves. Hidden, so RomM's save sync and other tools that
/// look at the saves leave it be.
pub const DIR: &str = ".backups";

/// How many copies of one game's save are kept.
pub const KEEP: usize = 5;

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Backup {
    pub path: PathBuf,
    /// When it was taken, in seconds since 1970 (UTC).
    pub secs: i64,
}

pub fn dir_of(root: &Path, platform: Platform) -> PathBuf {
    crate::root::saves_dir(root)
        .join(platform.dir_name())
        .join(DIR)
}

/// The game's backups, newest first.
pub fn list(root: &Path, platform: Platform, stem: &str) -> Vec<Backup> {
    let prefix = format!("{stem}.");
    let mut found: Vec<Backup> = std::fs::read_dir(dir_of(root, platform))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let stamp = name.strip_prefix(&prefix)?.strip_suffix(".sav")?;
            Some(Backup {
                secs: parse_stamp(stamp)?,
                path: e.path(),
            })
        })
        .collect();
    found.sort_by_key(|b| std::cmp::Reverse(b.secs));
    found
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

/// Copies `sav` in as the game's newest backup, unless the newest is the same bytes, and lets
/// the oldest go beyond `KEEP`. Failing is logged and does not hold the game up.
pub fn keep(root: &Path, platform: Platform, stem: &str, sav: &[u8]) {
    if let Err(e) = try_keep(root, platform, stem, sav) {
        eprintln!("slot: save backup: {stem}: {e}");
    }
}

fn try_keep(root: &Path, platform: Platform, stem: &str, sav: &[u8]) -> std::io::Result<()> {
    if sav.is_empty() {
        return Ok(());
    }
    let have = list(root, platform, stem);
    if let Some(newest) = have.first() {
        if std::fs::read(&newest.path).is_ok_and(|b| b == sav) {
            return Ok(());
        }
    }
    // A clock that is behind (a handheld before its Wi-Fi sets it) must not file a new copy
    // among the old ones, where it would be the first to go.
    let secs = have.first().map_or(0, |b| b.secs + 1).max(now_secs());
    let dir = dir_of(root, platform);
    std::fs::create_dir_all(&dir)?;
    atomic_write(&dir.join(format!("{stem}.{}.sav", format_stamp(secs))), sav)?;
    for old in list(root, platform, stem).into_iter().skip(KEEP) {
        let _ = std::fs::remove_file(old.path);
    }
    Ok(())
}

/// Puts `backup` in as the game's save. What is there now is kept as a backup first, and the
/// game's resume state is set aside, since it holds the old save's memory and would put it
/// straight back when the game next resumed.
pub fn restore(
    root: &Path,
    platform: Platform,
    core: Core,
    stem: &str,
    backup: &Backup,
) -> std::io::Result<()> {
    let bytes = std::fs::read(&backup.path)?;
    if let Some(current) = persist::read_sav(root, platform, stem)? {
        try_keep(root, platform, stem, &current)?;
    }
    persist::write_sav(root, platform, stem, &bytes)?;
    StateRing::new(root, platform, core, stem)
        .retire_resume(&slot_store::stamp_now())
        .map(drop)
}

/// What the player did on the backups page.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Step {
    Stay,
    Close,
    Restore(Backup),
}

/// The Save Backups page over a game: the copies by date, and a second press of A to be sure.
pub struct Picker {
    entries: Vec<Backup>,
    cursor: usize,
    sure: bool,
}

impl Picker {
    pub fn new(entries: Vec<Backup>) -> Self {
        Picker {
            entries,
            cursor: 0,
            sure: false,
        }
    }

    pub fn input(&mut self, action: Action) -> Step {
        let n = self.entries.len().max(1);
        match action {
            Action::GbaDown(Btn::Up) => {
                self.cursor = (self.cursor + n - 1) % n;
                self.sure = false;
            }
            Action::GbaDown(Btn::Down) => {
                self.cursor = (self.cursor + 1) % n;
                self.sure = false;
            }
            Action::GbaDown(Btn::A) => match (self.sure, self.entries.get(self.cursor)) {
                (true, Some(b)) => return Step::Restore(b.clone()),
                (false, Some(_)) => self.sure = true,
                _ => {}
            },
            Action::GbaDown(Btn::B) | Action::QuickMenu => match self.sure {
                true => self.sure = false,
                false => return Step::Close,
            },
            _ => {}
        }
        Step::Stay
    }

    /// The page, with dates in the player's time: `offset_secs` from UTC.
    pub fn page(&self, offset_secs: i64) -> ListPage {
        let rows = self
            .entries
            .iter()
            .map(|b| ListRow {
                label: when(b.secs + offset_secs),
                detail: std::fs::metadata(&b.path)
                    .map(|m| size_label(m.len()))
                    .unwrap_or_default(),
                bars: None,
                icon: None,
            })
            .collect();
        let (status, back, go) = match self.sure {
            true => (
                "Replace the save with this one? The game starts again",
                "Cancel",
                "Restore",
            ),
            false => ("Pick a save to go back to", "Back", "Restore"),
        };
        ListPage {
            title: "Save Backups".into(),
            status: status.into(),
            cursor: self.cursor,
            rows,
            legends: vec![
                Legend::new(ButtonLegend::B, back),
                Legend::new(ButtonLegend::A, go),
            ],
        }
    }
}

/// `2026-12-06  14:30`
fn when(secs: i64) -> String {
    let stamp = format_stamp(secs);
    format!("{}  {}", &stamp[..10], stamp[11..16].replace('-', ":"))
}

fn size_label(bytes: u64) -> String {
    match bytes {
        b if b >= 1024 * 1024 => format!("{:.1} MB", b as f64 / (1024.0 * 1024.0)),
        b if b >= 1024 => format!("{} KB", b.div_ceil(1024)),
        b => format!("{b} B"),
    }
}
