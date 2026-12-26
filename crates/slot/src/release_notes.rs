//! What changed in a release, as the release's author wrote it on GitHub.
//!
//! The notes are markdown. They are turned into plain lines for a text page, kept on the card when
//! an update is downloaded, and shown once when that version first starts.

use std::io;
use std::path::Path;

use slot_store::atomic_write;

/// The notes of the release last downloaded: its tag on the first line, the notes after it.
pub const NOTES_FILE: &str = "Config/release-notes.md";
/// The version whose notes were last shown.
pub const SHOWN_FILE: &str = "Config/whats-new-shown";

/// Markdown as plain lines: headings and emphasis lose their marks, links keep their text,
/// images, HTML and comments go, and bullets are dashes.
pub fn plain(markdown: &str) -> String {
    let text = markdown.replace("\r\n", "\n").replace('\r', "\n");
    let text = drop_between(&text, "<!--", "-->");
    let mut lines: Vec<String> = Vec::new();
    let mut fenced = false;
    for raw in text.lines() {
        let line = raw.trim_end();
        let bare = line.trim_start();
        if bare.starts_with("```") || bare.starts_with("~~~") {
            fenced = !fenced;
            continue;
        }
        if fenced {
            lines.push(line.to_string());
            continue;
        }
        if is_rule(bare) {
            lines.push(String::new());
            continue;
        }
        if is_table_rule(bare) {
            continue;
        }
        let indent = line.len() - bare.len();
        let bare = bare.trim_start_matches('>').trim_start();
        let hashes = bare.len() - bare.trim_start_matches('#').len();
        let heading = (1..=6).contains(&hashes) && bare[hashes..].starts_with(' ');
        let (marker, rest) = match bullet(bare) {
            Some(rest) => ("- ", rest),
            None if heading => ("", bare[hashes..].trim_start()),
            None => ("", bare),
        };
        if heading {
            lines.push(String::new());
        }
        let body = if rest.starts_with('|') {
            rest.trim_matches('|')
                .split('|')
                .map(inline)
                .filter(|cell| !cell.is_empty())
                .collect::<Vec<_>>()
                .join("  ")
        } else {
            inline(rest)
        };
        if body.is_empty() && marker.is_empty() {
            // A pure HTML tag line such as `</details>` is dropped without adding a break.
            if !(bare.starts_with('<') && bare.ends_with('>')) {
                lines.push(String::new());
            }
            continue;
        }
        let pad = " ".repeat(if marker.is_empty() { 0 } else { indent.min(8) });
        lines.push(format!("{pad}{marker}{}", body.trim()));
        if heading {
            lines.push(String::new());
        }
    }
    // One blank line between parts, none at either end.
    let mut out: Vec<&str> = Vec::new();
    for line in &lines {
        if line.is_empty() && out.last().is_none_or(|l| l.is_empty()) {
            continue;
        }
        out.push(line);
    }
    while out.last().is_some_and(|l| l.is_empty()) {
        out.pop();
    }
    out.join("\n")
}

/// `text` with every `open` .. `close` span removed, to the end if one is never closed.
fn drop_between(text: &str, open: &str, close: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(open) {
        out.push_str(&rest[..at]);
        match rest[at..].find(close) {
            Some(end) => rest = &rest[at + end + close.len()..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

fn is_rule(line: &str) -> bool {
    let marks: Vec<char> = line.chars().filter(|c| !c.is_whitespace()).collect();
    marks.len() >= 3 && marks.iter().all(|c| matches!(c, '-' | '*' | '_')) && {
        marks.iter().all(|c| *c == marks[0])
    }
}

/// The `| --- | --- |` line under a table's header.
fn is_table_rule(line: &str) -> bool {
    line.contains('-')
        && line.starts_with('|')
        && line.chars().all(|c| matches!(c, '|' | '-' | ':' | ' '))
}

/// What follows a bullet's mark, for a line that starts with one.
fn bullet(line: &str) -> Option<&str> {
    ["- ", "* ", "+ "]
        .iter()
        .find_map(|m| line.strip_prefix(m))
        .map(str::trim_start)
}

/// A line's own markup: links, images, HTML, emphasis and code, and the marks of a symbol or an
/// emoji the font has no shape for.
fn inline(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let chars: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        match c {
            '!' if chars.get(i + 1) == Some(&'[') => {
                // An image: its picture and its words both go.
                match link_end(&chars, i + 1) {
                    Some((_, end)) => i = end,
                    None => {
                        out.push(c);
                        i += 1;
                    }
                }
                continue;
            }
            '[' => {
                if let Some((text, end)) = link_end(&chars, i) {
                    out.push_str(&inline(&text));
                    i = end;
                    continue;
                }
            }
            '<' => {
                if let Some(end) = chars[i..].iter().position(|c| *c == '>') {
                    let tag: String = chars[i + 1..i + end].iter().collect();
                    let is_tag = tag
                        .trim_start_matches('/')
                        .starts_with(|c: char| c.is_ascii_alphabetic())
                        && !tag.contains("://");
                    if is_tag {
                        i += end + 1;
                        continue;
                    }
                    // An address in angle brackets reads as the address.
                    if tag.contains("://") {
                        out.push_str(&tag);
                        i += end + 1;
                        continue;
                    }
                }
            }
            '*' | '`' => {
                i += 1;
                continue;
            }
            '~' if chars.get(i + 1) == Some(&'~') => {
                i += 2;
                continue;
            }
            '_' if chars.get(i + 1) == Some(&'_') => {
                i += 2;
                continue;
            }
            // Nor has it an arrow, which stands between steps.
            '→' => {
                out.push('>');
                i += 1;
                continue;
            }
            c if unshaped(c) => {
                i += 1;
                continue;
            }
            _ => {}
        }
        out.push(c);
        i += 1;
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Emoji, dingbats and the marks that join or vary them.
fn unshaped(c: char) -> bool {
    matches!(c as u32, 0x1F000..=0x1FFFF | 0x2600..=0x27BF | 0x200D | 0xFE0F | 0x2B00..=0x2BFF)
}

/// For a `[text](target)` that starts at `at`: its text, and where it ends.
fn link_end(chars: &[char], at: usize) -> Option<(String, usize)> {
    let mut depth = 0;
    let mut close = None;
    for (i, c) in chars.iter().enumerate().skip(at) {
        match c {
            '[' => depth += 1,
            ']' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }
    let close = close?;
    if chars.get(close + 1) != Some(&'(') {
        return None;
    }
    let end = chars[close + 1..].iter().position(|c| *c == ')')? + close + 1;
    Some((chars[at + 1..close].iter().collect(), end + 1))
}

/// Keeps `notes` for `tag`, to be shown when that version first starts.
pub fn cache(root: &Path, tag: &str, notes: &str) -> io::Result<()> {
    std::fs::create_dir_all(root.join("Config"))?;
    atomic_write(&root.join(NOTES_FILE), format!("{tag}\n{notes}").as_bytes())
}

/// The notes kept and the tag they are of.
pub fn cached(root: &Path) -> Option<(String, String)> {
    let text = std::fs::read_to_string(root.join(NOTES_FILE)).ok()?;
    let (tag, notes) = text.split_once('\n')?;
    Some((tag.trim().to_string(), notes.to_string()))
}

/// Whether two versions are the same, a `v` or not.
fn same(a: &str, b: &str) -> bool {
    a.trim().trim_start_matches('v') == b.trim().trim_start_matches('v')
}

/// The notes to show now, with the version they are of: those kept from the download, when this
/// is the version that was downloaded and they have not been shown yet. Nothing for a pack put in
/// by hand, which has no notes kept, or for a version that has had its turn.
pub fn due(root: &Path) -> Option<(String, String)> {
    let installed = crate::update::installed_version(root)?;
    let (tag, notes) = cached(root)?;
    if !same(&tag, &installed) || notes.trim().is_empty() {
        return None;
    }
    let shown = std::fs::read_to_string(root.join(SHOWN_FILE)).unwrap_or_default();
    (!same(&shown, &installed)).then_some((tag, notes))
}

/// Writes down that `version`'s notes have had their turn.
pub fn mark_shown(root: &Path, version: &str) {
    let _ = std::fs::create_dir_all(root.join("Config"));
    let _ = atomic_write(&root.join(SHOWN_FILE), version.as_bytes());
}
