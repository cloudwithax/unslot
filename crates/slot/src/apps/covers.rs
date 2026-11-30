//! What a book shows on the shelf: its cover, a PDF's first page drawn out by mutool, or the
//! first lines of its text. Found in the background, a book at a time, and kept on the card.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::mpsc::{channel, Sender};
use std::sync::{Arc, Mutex};

use super::files::Kind;

/// Where the covers and first pages are kept, named for the book they show.
const KEPT: &str = "Config/.covers";
/// How much of a book's text its first page shows.
const OPENING: usize = 1500;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Look {
    Picture(PathBuf),
    Lines(Vec<String>),
    /// Nothing to show but the name.
    Plain,
}

type Found = Arc<Mutex<HashMap<PathBuf, Option<Look>>>>;

pub struct Covers {
    found: Found,
    ask: Sender<PathBuf>,
}

impl Covers {
    pub fn new(root: &Path) -> Covers {
        let found = Found::default();
        let (ask, asked) = channel::<PathBuf>();
        let (root, into) = (root.to_path_buf(), found.clone());
        // Ends when the app closes and the last asking goes with it.
        std::thread::spawn(move || {
            for path in asked {
                let look = look(&root, &path);
                into.lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(path, Some(look));
            }
        });
        Covers { found, ask }
    }

    /// What the book at `path` shows, once it has been found; asks for it the first time.
    pub fn get(&self, path: &Path) -> Option<Look> {
        let mut found = self.found.lock().unwrap_or_else(|e| e.into_inner());
        match found.get(path) {
            Some(look) => look.clone(),
            None => {
                found.insert(path.to_path_buf(), None);
                let _ = self.ask.send(path.to_path_buf());
                None
            }
        }
    }
}

fn look(root: &Path, path: &Path) -> Look {
    let Ok(meta) = std::fs::metadata(path) else {
        return Look::Plain;
    };
    let mut hash = crc32fast::Hasher::new();
    hash.update(path.as_os_str().as_encoded_bytes());
    hash.update(&meta.len().to_le_bytes());
    if let Ok(t) = meta.modified() {
        let secs = t
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        hash.update(&secs.to_le_bytes());
    }
    let kept = root.join(KEPT).join(format!("{:08x}.img", hash.finalize()));
    if kept.is_file() {
        return Look::Picture(kept);
    }
    let text = match Kind::of(path) {
        Kind::Pdf => {
            let _ = std::fs::create_dir_all(root.join(KEPT));
            let drawn = Command::new(super::reader::mutool(root))
                .args(["draw", "-q", "-F", "png", "-w", "240", "-h", "320", "-o"])
                .arg(&kept)
                .arg(path)
                .arg("1")
                .output();
            return match drawn {
                Ok(o) if o.status.success() && kept.is_file() => Look::Picture(kept),
                _ => Look::Plain,
            };
        }
        Kind::Epub => {
            let picture = super::epub::cover(path)
                .filter(|b| b.starts_with(&[0xFF, 0xD8, 0xFF]) || b.starts_with(b"\x89PNG"));
            if let Some(bytes) = picture {
                let _ = std::fs::create_dir_all(root.join(KEPT));
                if slot_store::atomic_write(&kept, &bytes).is_ok() {
                    return Look::Picture(kept);
                }
            }
            super::epub::read(path).map(|(_, text)| text)
        }
        Kind::Text => std::fs::read(path).ok().map(|b| {
            let b = &b[..b.len().min(OPENING * 2)];
            String::from_utf8_lossy(b).into_owned()
        }),
        _ => None,
    };
    let lines: Vec<String> = text
        .unwrap_or_default()
        .chars()
        .take(OPENING)
        .collect::<String>()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect();
    match lines.is_empty() {
        true => Look::Plain,
        false => Look::Lines(lines),
    }
}
