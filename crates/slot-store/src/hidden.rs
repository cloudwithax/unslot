//! The games kept off the shelves, in `Config/hidden.txt`: one path per line, from the root of
//! the card, as the player can write them. Lines starting with `#` and blank lines are kept as
//! they were written.

use std::path::Path;

use crate::atomic::atomic_write;
use crate::config::CONFIG_DIR;

pub const HIDDEN_FILE: &str = "hidden.txt";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HiddenGames {
    lines: Vec<String>,
}

/// A game's path as the list writes it: from the card's root, with `/` between folders.
pub fn hidden_key(root: &Path, rom: &Path) -> Option<String> {
    let rel = rom.strip_prefix(root).ok()?;
    let parts: Vec<_> = rel.iter().map(|p| p.to_string_lossy()).collect();
    Some(parts.join("/"))
}

fn entry(line: &str) -> Option<&str> {
    let line = line.trim();
    (!line.is_empty() && !line.starts_with('#')).then_some(line)
}

impl HiddenGames {
    pub fn parse(text: &str) -> Self {
        HiddenGames {
            lines: text.lines().map(str::to_string).collect(),
        }
    }

    pub fn read(root: &Path) -> Self {
        let text = std::fs::read(root.join(CONFIG_DIR).join(HIDDEN_FILE))
            .ok()
            .and_then(|b| String::from_utf8(b).ok())
            .unwrap_or_default();
        Self::parse(&text)
    }

    pub fn write(&self, root: &Path) -> std::io::Result<()> {
        let path = root.join(CONFIG_DIR).join(HIDDEN_FILE);
        if self.lines.is_empty() && !path.exists() {
            return Ok(());
        }
        let mut text = self.lines.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        atomic_write(&path, text.as_bytes())
    }

    pub fn contains(&self, path: &str) -> bool {
        self.lines
            .iter()
            .filter_map(|l| entry(l))
            .any(|e| e == path)
    }

    pub fn is_empty(&self) -> bool {
        self.lines.iter().all(|l| entry(l).is_none())
    }

    /// Hides the game, or brings it back; whether it is hidden now.
    pub fn toggle(&mut self, path: &str) -> bool {
        if self.contains(path) {
            self.lines.retain(|l| entry(l) != Some(path));
            return false;
        }
        self.lines.push(path.to_string());
        true
    }
}
