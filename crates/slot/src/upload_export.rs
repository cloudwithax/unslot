//! The other way through the Upload page: a backup of Saves, States and Config, the screenshots
//! on the card, and the logs with what a bug report needs. Served to whoever has the page open,
//! on the same terms as sending to it, and only while the Upload page is up.

use std::fs::File;
use std::io::{BufWriter, Read, Seek, SeekFrom, Write};
use std::net::TcpStream;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::zipout::ZipWriter;

/// What the backup holds, each under its own name in the zip.
pub const BACKUP_DIRS: [&str; 3] = ["Saves", "States", "Config"];
/// How much of the end of each log goes in the logs zip; the start of a long one is the least
/// use, and a phone should not wait on a crash dump.
pub const LOG_TAIL: u64 = 2 << 20;
/// What a backup leaves out, as paths from the card's root: a folder takes all in it. The page
/// has no sign-in, so whatever it hands out must not be a way into an account, the Wi-Fi, a
/// tunnel, or the kiosk lock. Restoring a backup means signing in again.
pub const WITHHELD: [&str; 9] = [
    "Config/romm.conf",
    "Config/screenscraper.conf",
    "Config/retroachievements.conf",
    "Config/retroshelf.conf",
    "Config/wifi.conf",
    "Config/kiosk.conf",
    "Config/wireguard",
    "Config/syncthing",
    "Config/browser",
];
const SHOTS_MAX: usize = 300;
const LEFT_OUT: &str = "[line left out: it looked like a credential]";

/// Answers `path` if it is one of this module's, else None for the page to carry on.
pub fn route(
    out: &mut TcpStream,
    root: &Path,
    path: &str,
    query: &str,
) -> Option<std::io::Result<()>> {
    Some(match path {
        "/backup.zip" => {
            let name = format!("unslot-backup-{}.zip", stamp());
            stream_zip(out, &name, |w| backup(root, w))
        }
        "/logs.zip" => {
            let name = format!("unslot-logs-{}.zip", stamp());
            stream_zip(out, &name, |w| logs(root, w))
        }
        "/screenshots" => reply_json(out, &shots_json(root)),
        "/screenshot" => {
            let name = crate::upload::decode(query.strip_prefix("name=").unwrap_or(""));
            match shot_path(root, &name) {
                Some(file) => send_png(out, &file),
                None => crate::upload::reply(out, "404 Not Found", "text/plain", "No such picture"),
            }
        }
        _ => return None,
    })
}

fn stamp() -> String {
    slot_store::format_stamp(now())
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn mtime(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

/// Sends the headers, then the zip `fill` writes as it is written, with no length: the end of
/// the connection is its end.
fn stream_zip(
    out: &mut TcpStream,
    filename: &str,
    fill: impl FnOnce(&mut ZipWriter<BufWriter<&mut TcpStream>>) -> std::io::Result<()>,
) -> std::io::Result<()> {
    out.set_write_timeout(Some(Duration::from_secs(30)))?;
    write!(
        out,
        "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Disposition: attachment; filename=\"{filename}\"\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
    )?;
    let mut zip = ZipWriter::new(BufWriter::with_capacity(64 << 10, out));
    fill(&mut zip)?;
    zip.finish()?.flush()
}

fn reply_json(out: &mut TcpStream, body: &str) -> std::io::Result<()> {
    crate::upload::reply(out, "200 OK", "application/json", body)
}

/// A name left out of a backup: a temp file a write was cut off in, or anything hidden.
pub fn is_junk(name: &str) -> bool {
    name.starts_with('.')
        || name.ends_with('~')
        || [".tmp", ".part"].iter().any(|e| name.ends_with(e))
}

/// Every file under `dir` that is not junk, as a path from `root`, folders in name order.
fn walk(root: &Path, dir: &Path, found: &mut Vec<String>) {
    let mut entries: Vec<_> = std::fs::read_dir(root.join(dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.file_name().into_string().ok()?, e.file_type().ok()?)))
        .filter(|(name, _)| !is_junk(name))
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    for (name, kind) in entries {
        let rel = dir.join(&name);
        if kind.is_dir() {
            walk(root, &rel, found);
        } else if kind.is_file() {
            found.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

/// Whether a path from the root is one a backup leaves out. FAT does not tell `Wifi.conf` from
/// `wifi.conf`, so neither does this.
pub fn is_withheld(rel: &str) -> bool {
    let rel = rel.to_ascii_lowercase();
    WITHHELD.iter().any(|w| {
        let w = w.to_ascii_lowercase();
        rel == w || rel.strip_prefix(&w).is_some_and(|r| r.starts_with('/'))
    })
}

/// Saves, States and Config, stored as they are on the card, but for what `WITHHELD` names.
pub fn backup(root: &Path, zip: &mut ZipWriter<impl Write>) -> std::io::Result<()> {
    for top in BACKUP_DIRS {
        let mut files = Vec::new();
        walk(root, Path::new(top), &mut files);
        for rel in files.into_iter().filter(|rel| !is_withheld(rel)) {
            // One that went while the list was made is not worth stopping for.
            let Ok(mut file) = File::open(root.join(&rel)) else {
                continue;
            };
            let Ok(meta) = file.metadata() else { continue };
            if meta.len() >= u64::from(u32::MAX) {
                continue;
            }
            zip.add_reader(&rel, mtime(&meta), &mut file)?;
        }
    }
    Ok(())
}

/// Logs, scrubbed, and a note of the version and handheld.
pub fn logs(root: &Path, zip: &mut ZipWriter<impl Write>) -> std::io::Result<()> {
    zip.add_bytes("diagnostics.txt", now(), diagnostics(root).as_bytes())?;
    let mut files = Vec::new();
    walk(root, Path::new("Logs"), &mut files);
    for rel in files {
        if rel.ends_with(".conf") {
            continue;
        }
        let Some((text, when)) = read_log(&root.join(&rel)) else {
            continue;
        };
        zip.add_bytes(&rel, when, scrub(&text).as_bytes())?;
    }
    Ok(())
}

/// The end of a text log, and when it was last written; None for what is not text.
fn read_log(path: &Path) -> Option<(String, i64)> {
    let mut file = File::open(path).ok()?;
    let meta = file.metadata().ok()?;
    let cut = meta.len().saturating_sub(LOG_TAIL);
    file.seek(SeekFrom::Start(cut)).ok()?;
    let mut bytes = Vec::new();
    file.take(LOG_TAIL).read_to_end(&mut bytes).ok()?;
    if bytes.contains(&0) {
        return None;
    }
    let mut text = String::from_utf8_lossy(&bytes).into_owned();
    if cut > 0 {
        // The first line is likely half of one.
        let from = text.find('\n').map_or(0, |i| i + 1);
        text = format!("[earlier lines left out]\n{}", &text[from..]);
    }
    Some((text, mtime(&meta)))
}

/// The release, handheld and OS, as About tells them.
pub fn diagnostics(root: &Path) -> String {
    let build = crate::build_info::Build::current();
    let first = |path: &str| {
        std::fs::read_to_string(path).ok().and_then(|t| {
            t.lines()
                .map(str::trim)
                .find(|l| !l.is_empty())
                .map(String::from)
        })
    };
    let os = crate::about::os(
        crate::pak::CHIP,
        crate::baseos::var("BASEOS_VERSION"),
        first("/etc/version"),
        first("/proc/sys/kernel/osrelease"),
    );
    let mut text = format!(
        "unslot {}\nBuild {}{} {}\nDevice {}\nOS {os}\n",
        crate::about::version(Some(root)),
        build.hash,
        if build.dirty { " (changed)" } else { "" },
        build.date,
        crate::about::device(
            crate::baseos::var("BASEOS_MODEL"),
            crate::baseos::var("BASEOS_TARGET"),
            crate::pak::CHIP,
        ),
    );
    if let Some(space) = crate::disk::space(root) {
        text.push_str(&format!(
            "Card {} used of {}\n",
            slot_ui::size_label(space.used),
            slot_ui::size_label(space.total)
        ));
    }
    text
}

/// Whether a line of a log looks to carry a login, a token or a Wi-Fi key.
pub fn looks_secret(line: &str) -> bool {
    let low = line.to_ascii_lowercase();
    const MARKS: [&str; 12] = [
        "password",
        "passwd",
        "passphrase",
        "psk",
        "token",
        "secret",
        "authorization",
        "bearer",
        "api_key",
        "apikey",
        "api-key",
        "pwd=",
    ];
    MARKS.iter().any(|m| low.contains(m)) || low.split_whitespace().any(has_userinfo)
}

/// `scheme://user:pass@host`.
fn has_userinfo(word: &str) -> bool {
    word.split_once("://").is_some_and(|(_, rest)| {
        rest.split('/')
            .next()
            .is_some_and(|auth| auth.contains('@'))
    })
}

/// `text` with each line that looks like a credential replaced by a note that it was there.
pub fn scrub(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for line in text.split_inclusive('\n') {
        if looks_secret(line) {
            out.push_str(LEFT_OUT);
            out.push('\n');
        } else {
            out.push_str(line);
        }
    }
    out
}

/// A screenshot's file name, as `screenshot::save_rgba` makes it.
fn is_shot(name: &str) -> bool {
    name.starts_with("Screenshot_")
        && name.to_ascii_lowercase().ends_with(".png")
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_. ".contains(c))
}

/// Where the screenshot called `name` is, if it is one: a lone file name, in Pictures.
pub fn shot_path(root: &Path, name: &str) -> Option<std::path::PathBuf> {
    let rel = crate::upload::relative(name)?;
    let mut parts = rel.iter();
    let (Some(only), None) = (parts.next(), parts.next()) else {
        return None;
    };
    let file = root.join(crate::screenshot::DIR).join(only);
    (is_shot(only.to_str()?) && file.is_file()).then_some(file)
}

/// The screenshots, newest first, as the page lists them.
pub fn shots_json(root: &Path) -> String {
    let mut shots: Vec<(i64, String, u64)> = std::fs::read_dir(root.join(crate::screenshot::DIR))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let meta = e.metadata().ok()?;
            (is_shot(&name) && meta.is_file()).then(|| (mtime(&meta), name, meta.len()))
        })
        .collect();
    shots.sort_by(|a, b| b.cmp(a));
    shots.truncate(SHOTS_MAX);
    let rows: Vec<String> = shots
        .iter()
        .map(|(_, name, size)| {
            format!(
                "{{\"name\":{},\"size\":{size}}}",
                crate::upload::json_string(name)
            )
        })
        .collect();
    format!("{{\"shots\":[{}]}}", rows.join(","))
}

fn send_png(out: &mut TcpStream, file: &Path) -> std::io::Result<()> {
    let mut f = File::open(file)?;
    let len = f.metadata()?.len();
    out.set_write_timeout(Some(Duration::from_secs(30)))?;
    write!(
        out,
        "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: {len}\r\nContent-Disposition: inline; filename=\"{}\"\r\nCache-Control: max-age=3600\r\nConnection: close\r\n\r\n",
        file.file_name().and_then(|n| n.to_str()).unwrap_or("screenshot.png")
    )?;
    std::io::copy(&mut f, out)?;
    out.flush()
}
