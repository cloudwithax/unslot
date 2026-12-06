//! A page a phone on the same Wi-Fi opens, from the code on the Upload page, to send the card any
//! file or folder, a bezel or a wallpaper. Up only while the Upload page is open.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use slot_store::Platform;

use crate::apps::files::Kind;
use crate::custom_cores::{
    extract_core_from_bytes, inspect_github, install_custom_core, GitHubInspection,
};

/// The port asked for first; any free one if something else has it.
pub const PORT: u16 = 8080;
const WALLPAPER: &str = "wallpaper";
const WALLPAPER_MAX: u64 = 64 << 20;
/// `to` for a bezel: this, then the system's folder, as `bezel:GBA`.
const BEZEL: &str = "bezel:";
const BEZEL_MAX: u64 = 32 << 20;
/// `to` for an external libretro core upload: `core` (auto-detect) or `core:GBA,GB`.
const CORE: &str = "core";
const CORE_PREFIX: &str = "core:";
const CORE_MAX: u64 = 64 << 20;
/// `to` for a folder picked on the page: this, then its path from the card's root.
const FOLDER: &str = "dir:";
/// `to` for files each put where its kind goes.
const SORT: &str = "sort";
/// Where Sort for Me puts what nothing on the card opens.
pub const DOWNLOADS: &str = "Downloads";

/// A file that has come in whole.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Landed {
    /// In `wallpaper::OWN`, by its name.
    Wallpaper(String),
    BootLogo(String),
    /// In the system's games folder, by its name.
    Game(Platform, String),
    /// In the system's folder in `bezel::GAME_BEZELS`, by its name: a PNG, or the `.info`
    /// beside one that says where its window is.
    Bezel(Platform, String),
    /// An external libretro core installed into `Cores/`.
    Core(String),
    /// Anywhere else on the card, by its path from the root.
    File(PathBuf),
}

pub struct Upload {
    pub port: u16,
    stop: Arc<AtomicBool>,
    landed: Receiver<Landed>,
}

impl Upload {
    pub fn start(root: &Path) -> std::io::Result<Upload> {
        let listener = TcpListener::bind((Ipv4Addr::UNSPECIFIED, PORT))
            .or_else(|_| TcpListener::bind((Ipv4Addr::UNSPECIFIED, 0)))?;
        listener.set_nonblocking(true)?;
        let port = listener.local_addr()?.port();
        let stop = Arc::new(AtomicBool::new(false));
        let (tx, landed) = channel();
        let (root, halt) = (root.to_path_buf(), stop.clone());
        std::thread::Builder::new()
            .name("slot-upload".into())
            .spawn(move || serve(listener, &root, &halt, &tx))?;
        Ok(Upload { port, stop, landed })
    }

    /// What has come in since the last look.
    pub fn landed(&self) -> Vec<Landed> {
        self.landed.try_iter().collect()
    }
}

impl Drop for Upload {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

fn serve(listener: TcpListener, root: &Path, stop: &AtomicBool, tx: &Sender<Landed>) {
    let inspected: Mutex<Option<(String, GitHubInspection)>> = Mutex::new(None);
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                if let Err(e) = handle(stream, root, tx, &inspected) {
                    eprintln!("slot: upload: {e}");
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(50));
            }
            Err(e) => {
                eprintln!("slot: upload: {e}");
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

fn handle(
    stream: TcpStream,
    root: &Path,
    tx: &Sender<Landed>,
    inspected: &Mutex<Option<(String, GitHubInspection)>>,
) -> std::io::Result<()> {
    stream.set_nonblocking(false)?;
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut out = stream.try_clone()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line)?;
    let mut parts = line.split_whitespace();
    let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let mut length = None;
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header)? == 0 || header.trim().is_empty() {
            break;
        }
        if let Some((key, value)) = header.split_once(':') {
            if key.trim().eq_ignore_ascii_case("content-length") {
                length = value.trim().parse::<u64>().ok();
            }
        }
    }
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if method == "GET" {
        if let Some(sent) = crate::upload_export::route(&mut out, root, path, query) {
            return sent;
        }
    }
    match (method, path) {
        ("GET", "/") => reply(&mut out, "200 OK", "text/html; charset=utf-8", &page()),
        ("GET", "/folders") => match param(query, "path").as_deref().map(relative) {
            Some(Some(dir)) => {
                let json = folders(root, &dir);
                reply(&mut out, "200 OK", "application/json", &json)
            }
            _ => reply(&mut out, "400 Bad Request", "text/plain", "No such folder"),
        },
        ("POST", "/folder") => match param(query, "path").as_deref().map(relative) {
            Some(Some(dir)) if !dir.as_os_str().is_empty() => {
                match std::fs::create_dir_all(root.join(dir)) {
                    Ok(()) => reply(&mut out, "200 OK", "text/plain", "Made"),
                    Err(e) => reply(
                        &mut out,
                        "500 Internal Server Error",
                        "text/plain",
                        &e.to_string(),
                    ),
                }
            }
            _ => reply(
                &mut out,
                "400 Bad Request",
                "text/plain",
                "That name will not do",
            ),
        },
        ("GET", "/cores") => {
            let json = cores_json(root);
            reply(&mut out, "200 OK", "application/json", &json)
        }
        ("POST", "/core/github/inspect") => {
            let repo = param(query, "repo").unwrap_or_default();
            match inspect_github(&repo) {
                Ok(found) => {
                    let body = inspection_json(&found);
                    if let Ok(mut guard) = inspected.lock() {
                        *guard = Some((repo.trim().to_string(), found));
                    }
                    reply(&mut out, "200 OK", "application/json", &body)
                }
                Err(why) => reply(
                    &mut out,
                    "400 Bad Request",
                    "application/json",
                    &error_json(&why),
                ),
            }
        }
        ("POST", "/core/github/install") => {
            let repo = param(query, "repo").unwrap_or_default();
            let raw_plats = param(query, "platforms").unwrap_or_default();
            let found = {
                let cached = inspected.lock().ok().and_then(|guard| {
                    guard
                        .as_ref()
                        .filter(|(k, ins)| {
                            k.eq_ignore_ascii_case(repo.trim())
                                || ins.repo.eq_ignore_ascii_case(repo.trim())
                        })
                        .map(|(_, ins)| ins.clone())
                });
                match cached {
                    Some(ins) => Ok(ins),
                    None => inspect_github(&repo),
                }
            };
            match found {
                Ok(ins) => {
                    let platforms = parse_platform_list(&raw_plats, &ins.core.inferred_platforms);
                    match install_custom_core(
                        root,
                        &ins.core,
                        platforms,
                        Some(ins.repo.clone()),
                        Some(ins.tag.clone()),
                    ) {
                        Ok(custom) => {
                            let _ = tx.send(Landed::Core(custom.name.clone()));
                            let body = format!(
                                "{{\"ok\":true,\"id\":{},\"name\":{},\"platforms\":[{}]}}",
                                json_string(&custom.id),
                                json_string(&custom.name),
                                custom
                                    .platforms
                                    .iter()
                                    .map(|p| json_string(p.dir_name()))
                                    .collect::<Vec<_>>()
                                    .join(","),
                            );
                            reply(&mut out, "200 OK", "application/json", &body)
                        }
                        Err(why) => reply(
                            &mut out,
                            "400 Bad Request",
                            "application/json",
                            &error_json(&why),
                        ),
                    }
                }
                Err(why) => reply(
                    &mut out,
                    "400 Bad Request",
                    "application/json",
                    &error_json(&why),
                ),
            }
        }
        ("DELETE", "/core") | ("POST", "/core/remove") => {
            let id = param(query, "id").unwrap_or_default();
            if id.is_empty() {
                return reply(
                    &mut out,
                    "400 Bad Request",
                    "application/json",
                    &error_json("Missing core id"),
                );
            }
            match slot_store::remove_custom_core(root, &id) {
                Ok(Some(_)) => reply(&mut out, "200 OK", "application/json", "{\"ok\":true}"),
                Ok(None) => reply(
                    &mut out,
                    "404 Not Found",
                    "application/json",
                    &error_json("Core not found"),
                ),
                Err(e) => reply(
                    &mut out,
                    "500 Internal Server Error",
                    "application/json",
                    &error_json(&e.to_string()),
                ),
            }
        }
        ("PUT", "/upload") | ("POST", "/upload") => {
            let Some(length) = length else {
                return reply(&mut out, "411 Length Required", "text/plain", "No length");
            };
            let to = param(query, "to").unwrap_or_default();
            let name = param(query, "name").unwrap_or_default();
            if to == CORE || to.starts_with(CORE_PREFIX) {
                if length > CORE_MAX {
                    return reply(
                        &mut out,
                        "400 Bad Request",
                        "text/plain",
                        "That core archive is too big",
                    );
                }
                let mut bytes = Vec::with_capacity(length as usize);
                if let Err(e) = reader.take(length).read_to_end(&mut bytes) {
                    return reply(
                        &mut out,
                        "500 Internal Server Error",
                        "text/plain",
                        &e.to_string(),
                    );
                }
                if bytes.len() as u64 != length {
                    return reply(
                        &mut out,
                        "400 Bad Request",
                        "text/plain",
                        "The file did not all arrive",
                    );
                }
                match extract_core_from_bytes(&name, &bytes, None) {
                    Ok(extracted) => {
                        let raw_plats = to.strip_prefix(CORE_PREFIX).unwrap_or("");
                        let platforms =
                            parse_platform_list(raw_plats, &extracted.inferred_platforms);
                        match install_custom_core(root, &extracted, platforms, None, None) {
                            Ok(custom) => {
                                let plats: String = custom
                                    .platforms
                                    .iter()
                                    .map(|p| p.dir_name())
                                    .collect::<Vec<_>>()
                                    .join(", ");
                                let msg = format!("Installed {} ({plats})", custom.name);
                                let _ = tx.send(Landed::Core(custom.name));
                                reply(&mut out, "200 OK", "text/plain", &msg)
                            }
                            Err(why) => reply(&mut out, "400 Bad Request", "text/plain", &why),
                        }
                    }
                    Err(why) => reply(&mut out, "400 Bad Request", "text/plain", &why),
                }
            } else {
                match place(root, &to, &name, length) {
                    Ok((dest, _)) if free_bytes(&dest).is_some_and(|free| free < length) => reply(
                        &mut out,
                        "507 Insufficient Storage",
                        "text/plain",
                        "Not enough room on the card",
                    ),
                    Ok((dest, landed)) => {
                        let mut body = reader.take(length);
                        match save(&mut body, &dest, length) {
                            Ok(()) => {
                                let saved = match &landed {
                                    Landed::File(path) => match path.parent() {
                                        Some(dir) if !dir.as_os_str().is_empty() => {
                                            format!("Saved in {}", dir.display())
                                        }
                                        _ => "Saved".into(),
                                    },
                                    Landed::Game(platform, _) => {
                                        format!("On the {} shelf", platform.name())
                                    }
                                    _ => "Saved".into(),
                                };
                                let _ = tx.send(landed);
                                reply(&mut out, "200 OK", "text/plain", &saved)
                            }
                            Err(e) => {
                                reply(&mut out, "500 Internal Server Error", "text/plain", &e)
                            }
                        }
                    }
                    Err(why) => reply(&mut out, "400 Bad Request", "text/plain", why),
                }
            }
        }
        _ => reply(&mut out, "404 Not Found", "text/plain", "Not here"),
    }
}

/// Where a file sent `to` a wallpaper, a system's dir or a folder, called `name`, goes, or why
/// it cannot. A file sent to a folder or to be sorted can bring the folders it was in with it,
/// as `Album/01 Song.mp3`.
pub fn place(
    root: &Path,
    to: &str,
    name: &str,
    length: u64,
) -> Result<(PathBuf, Landed), &'static str> {
    if to == SORT || to.starts_with(FOLDER) {
        let rel = relative(name).filter(|r| !r.as_os_str().is_empty());
        let rel = rel.ok_or("That name will not do")?;
        let rel = match to.strip_prefix(FOLDER) {
            Some(dir) => relative(dir).ok_or("No such folder")?.join(rel),
            None => sorted(&rel),
        };
        return Ok((root.join(&rel), landed(rel)));
    }
    if name.is_empty() || name.starts_with('.') || name.contains(['/', '\\']) || name.contains("..")
    {
        return Err("That name will not do");
    }
    let ext = Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("");
    if to == "bootlogo" {
        if !["png", "jpg", "jpeg", "bmp"]
            .iter()
            .any(|x| ext.eq_ignore_ascii_case(x))
        {
            return Err("A boot logo is a PNG, a JPEG or a BMP");
        }
        if length > 8 << 20 {
            return Err("That picture is too big");
        }
        return Ok((
            root.join(crate::bootlogo::OWN).join(name),
            Landed::BootLogo(name.into()),
        ));
    }
    if to == WALLPAPER {
        if !["png", "jpg", "jpeg"]
            .iter()
            .any(|x| ext.eq_ignore_ascii_case(x))
        {
            return Err("A wallpaper is a PNG or a JPEG");
        }
        if length > WALLPAPER_MAX {
            return Err("That picture is too big");
        }
        let dest = root.join(crate::wallpaper::OWN).join(name);
        return Ok((dest, Landed::Wallpaper(name.to_string())));
    }
    if let Some(system) = to.strip_prefix(BEZEL) {
        let platform = Platform::from_key(system).ok_or("No such system")?;
        if !["png", "info", "cfg"]
            .iter()
            .any(|x| ext.eq_ignore_ascii_case(x))
        {
            return Err("A bezel is a PNG, with its .info, or a RetroArch overlay's .cfg");
        }
        if length > BEZEL_MAX {
            return Err("That bezel is too big");
        }
        let dest = root
            .join(crate::bezel::GAME_BEZELS)
            .join(platform.dir_name())
            .join(name);
        return Ok((dest, Landed::Bezel(platform, name.to_string())));
    }
    let platform = Platform::from_key(to).ok_or("No such system")?;
    // A patch goes beside its game, to be applied as the game loads; it is not a game.
    if crate::patch::is_patch(Path::new(name)) {
        let rel = Path::new("Games").join(platform.dir_name()).join(name);
        return Ok((root.join(&rel), Landed::File(rel)));
    }
    if !platform.accepts(Path::new(name)) {
        return Err("That system does not take that kind of file");
    }
    let dest = root.join("Games").join(platform.dir_name()).join(name);
    Ok((dest, Landed::Game(platform, name.to_string())))
}

/// A path from the card's root as the page sends it, or None if any part of it climbs out of
/// the card or is hidden. Empty is the root.
pub(crate) fn relative(path: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in path.split('/').filter(|p| !p.is_empty()) {
        if part.starts_with('.') || part.contains('\\') {
            return None;
        }
        out.push(part);
    }
    Some(out)
}

/// Where Sort for Me puts a file: a game on the shelf of the one system that takes it, music,
/// books, pictures, ports and cheat files in the folders their apps read, keeping the folders it came in, and
/// anything else in Downloads.
fn sorted(rel: &Path) -> PathBuf {
    let name = rel.file_name().unwrap_or_default();
    let lower = name.to_string_lossy().to_lowercase();
    let mut games = Platform::ALL
        .into_iter()
        .filter(|p| !matches!(p, Platform::Ports | Platform::Apps))
        // Any PNG would be a PICO-8 cart, so only one named as one is.
        .filter(|p| p.accepts(rel) && (!lower.ends_with(".png") || lower.ends_with(".p8.png")));
    if let (Some(platform), None) = (games.next(), games.next()) {
        return Path::new("Games").join(platform.dir_name()).join(name);
    }
    // A cheat file names no system, so it keeps the folders it came in: send a system's folder
    // of them and each lands in `Cheats/<folder>`.
    if lower.ends_with(".cht") {
        return Path::new(crate::cheats::DIR).join(rel);
    }
    let top = match crate::apps::files::Kind::of(rel) {
        Kind::Picture | Kind::Video => "Pictures",
        Kind::Audio => crate::apps::music::DIR,
        Kind::Text | Kind::Epub | Kind::Pdf => "Books",
        Kind::Script => "Ports",
        Kind::Folder | Kind::Other => DOWNLOADS,
    };
    Path::new(top).join(rel)
}

/// What landing at `rel` is: a game when it is right in a system's folder.
fn landed(rel: PathBuf) -> Landed {
    let mut parts = rel.iter().filter_map(|p| p.to_str());
    if let (Some("Games"), Some(dir), Some(name), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    {
        if let Some(platform) =
            Platform::from_key(dir).filter(|_| !crate::patch::is_patch(Path::new(name)))
        {
            return Landed::Game(platform, name.to_string());
        }
    }
    Landed::File(rel)
}

/// The folders in `dir` on the card, for the page to walk, with a system's name beside its
/// games folder, and the room left on the card.
fn folders(root: &Path, dir: &Path) -> String {
    let mut names: Vec<String> = std::fs::read_dir(root.join(dir))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.starts_with('.'))
        .collect();
    names.sort_by_key(|n| n.to_lowercase());
    let in_games = dir == Path::new("Games");
    let rows: Vec<String> = names
        .iter()
        .map(|n| {
            let system = Platform::from_key(n)
                .filter(|_| in_games)
                .map(Platform::name);
            format!(
                "{{\"name\":{},\"system\":{}}}",
                json_string(n),
                system.map_or("null".into(), json_string)
            )
        })
        .collect();
    format!(
        "{{\"path\":{},\"folders\":[{}],\"free\":{}}}",
        json_string(&dir.to_string_lossy()),
        rows.join(","),
        free_bytes(&root.join(dir)).map_or("null".into(), |b| b.to_string())
    )
}

pub(crate) fn json_string(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn error_json(why: &str) -> String {
    format!("{{\"ok\":false,\"error\":{}}}", json_string(why))
}

fn parse_platform_list(raw: &str, fallback: &[Platform]) -> Vec<Platform> {
    let mut out = Vec::new();
    for part in raw.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if let Some(p) = Platform::from_key(part) {
            if !matches!(p, Platform::Ports | Platform::Apps) && !out.contains(&p) {
                out.push(p);
            }
        }
    }
    if out.is_empty() {
        fallback.to_vec()
    } else {
        out
    }
}

fn cores_json(root: &Path) -> String {
    let cores: Vec<String> = slot_store::read_custom_cores(root)
        .into_iter()
        .map(|c| {
            let plats: Vec<String> = c
                .platforms
                .iter()
                .map(|p| json_string(p.dir_name()))
                .collect();
            format!(
                "{{\"id\":{},\"name\":{},\"file\":{},\"platforms\":[{}],\"repo\":{},\"tag\":{}}}",
                json_string(&c.id),
                json_string(&c.name),
                json_string(&c.file),
                plats.join(","),
                c.repo.as_deref().map_or("null".into(), json_string),
                c.tag.as_deref().map_or("null".into(), json_string),
            )
        })
        .collect();
    let platforms: Vec<String> = Platform::ALL
        .iter()
        .filter(|p| !matches!(p, Platform::Ports | Platform::Apps))
        .map(|p| {
            format!(
                "{{\"key\":{},\"name\":{}}}",
                json_string(p.dir_name()),
                json_string(p.name()),
            )
        })
        .collect();
    format!(
        "{{\"cores\":[{}],\"platforms\":[{}]}}",
        cores.join(","),
        platforms.join(","),
    )
}

fn inspection_json(ins: &GitHubInspection) -> String {
    let plats: Vec<String> = ins
        .core
        .inferred_platforms
        .iter()
        .map(|p| json_string(p.dir_name()))
        .collect();
    format!(
        "{{\"ok\":true,\"repo\":{},\"tag\":{},\"asset\":{},\"id\":{},\"name\":{},\"file\":{},\"version\":{},\"sha256\":{},\"platforms\":[{}]}}",
        json_string(&ins.repo),
        json_string(&ins.tag),
        json_string(&ins.asset_name),
        json_string(&ins.core.id),
        json_string(&ins.core.name),
        json_string(&ins.core.file_name),
        ins.core
            .version
            .as_deref()
            .map_or("null".into(), json_string),
        json_string(&ins.core.sha256),
        plats.join(","),
    )
}

/// The room left where `path` is going, from the nearest folder of it that is there.
fn free_bytes(path: &Path) -> Option<u64> {
    let dir = path.ancestors().find(|d| d.is_dir())?;
    crate::disk::free_bytes(dir)
}

/// Writes the body beside `dest` and moves it into place once it is all there.
fn save(body: &mut impl Read, dest: &Path, length: u64) -> Result<(), String> {
    let dir = dest.parent().ok_or("no folder")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut part = dest.as_os_str().to_owned();
    part.push(".part");
    let part = PathBuf::from(part);
    let got = std::fs::File::create(&part)
        .and_then(|mut f| std::io::copy(body, &mut f).and_then(|n| f.sync_all().map(|_| n)));
    match got {
        Ok(n) if n == length => std::fs::rename(&part, dest).map_err(|e| e.to_string()),
        Ok(_) => {
            let _ = std::fs::remove_file(&part);
            Err("The file did not all arrive".into())
        }
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e.to_string())
        }
    }
}

pub(crate) fn reply(
    out: &mut TcpStream,
    status: &str,
    kind: &str,
    body: &str,
) -> std::io::Result<()> {
    write!(
        out,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    )?;
    out.flush()
}

fn param(query: &str, key: &str) -> Option<String> {
    query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .find(|(k, _)| *k == key)
        .map(|(_, v)| decode(v))
}

/// Undoes a URL's percent escapes, and `+` for a space.
pub fn decode(text: &str) -> String {
    let raw = text.as_bytes();
    let mut bytes = Vec::with_capacity(raw.len());
    let mut i = 0;
    while i < raw.len() {
        match raw[i] {
            b'%' if i + 2 < raw.len() => {
                let hex = std::str::from_utf8(&raw[i + 1..i + 3]).ok();
                match hex.and_then(|h| u8::from_str_radix(h, 16).ok()) {
                    Some(b) => {
                        bytes.push(b);
                        i += 3;
                    }
                    None => {
                        bytes.push(b'%');
                        i += 1;
                    }
                }
            }
            b'+' => {
                bytes.push(b' ');
                i += 1;
            }
            b => {
                bytes.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn page() -> String {
    let systems: String = Platform::ALL
        .iter()
        .filter(|p| !matches!(p, Platform::Ports | Platform::Apps))
        .map(|p| format!("<option value=\"{}\">{}</option>", p.dir_name(), p.name()))
        .collect();
    PAGE.replace("{BRAND}", BRAND)
        .replace("{SYSTEMS}", &systems)
        .replace("{WALLPAPER}", WALLPAPER)
        .replace("{BEZEL}", BEZEL)
        .replace("{FOLDER}", FOLDER)
        .replace("{SORT}", SORT)
}

/// The page, in the look of unslot.clxud.dev: its colours, its type and its rounded tabs.
/// Everything is inline, as the phone may have no way out to the internet.
const PAGE: &str = include_str!("upload.html");
const BRAND: &str = include_str!("../../../assets/brand/unslot-dark.svg");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bezel_goes_in_its_systems_folder() {
        let root = Path::new("/card");
        let (dest, landed) = place(root, "bezel:GBA", "Frame.png", 1000).unwrap();
        assert_eq!(dest, root.join("Bezels/GBA/Frame.png"));
        assert_eq!(landed, Landed::Bezel(Platform::Gba, "Frame.png".into()));
        let (dest, _) = place(root, "bezel:GBA", "Frame.info", 100).unwrap();
        assert_eq!(dest, root.join("Bezels/GBA/Frame.info"));
        let (dest, _) = place(root, "bezel:GBA", "Overlay.cfg", 100).unwrap();
        assert_eq!(dest, root.join("Bezels/GBA/Overlay.cfg"));
    }

    #[test]
    fn a_bezel_must_be_a_png_for_a_real_system_and_not_too_big() {
        let root = Path::new("/card");
        assert!(place(root, "bezel:GBA", "frame.jpg", 10).is_err());
        assert!(place(root, "bezel:NOPE", "frame.png", 10).is_err());
        assert!(place(root, "bezel:GBA", "frame.png", BEZEL_MAX + 1).is_err());
        assert!(place(root, "bezel:GBA", "../frame.png", 10).is_err());
        assert!(place(root, "bezel:GBA", ".frame.png", 10).is_err());
    }

    #[test]
    fn wallpapers_and_games_still_land_where_they_did() {
        let root = Path::new("/card");
        let (dest, _) = place(root, WALLPAPER, "sky.jpg", 10).unwrap();
        assert_eq!(dest, root.join(crate::wallpaper::OWN).join("sky.jpg"));
        let (dest, landed) = place(root, "GBA", "game.gba", 10).unwrap();
        assert_eq!(dest, root.join("Games/GBA/game.gba"));
        assert_eq!(landed, Landed::Game(Platform::Gba, "game.gba".into()));
    }

    #[test]
    fn sort_for_me_puts_each_file_where_its_app_or_shelf_reads() {
        let root = Path::new("/card");
        let to = |name| place(root, SORT, name, 10).unwrap();
        assert_eq!(
            to("Pokemon.gba"),
            (
                root.join("Games/GBA/Pokemon.gba"),
                Landed::Game(Platform::Gba, "Pokemon.gba".into())
            )
        );
        // A game in a folder goes on the shelf by itself.
        assert_eq!(
            to("Stuff/Celeste.p8.png").0,
            root.join("Games/PICO8/Celeste.p8.png")
        );
        assert_eq!(to("Trip/beach.png").0, root.join("Pictures/Trip/beach.png"));
        assert_eq!(
            to("Album/01 Song.mp3"),
            (
                root.join("Music/Album/01 Song.mp3"),
                Landed::File("Music/Album/01 Song.mp3".into())
            )
        );
        assert_eq!(to("clip.mp4").0, root.join("Pictures/clip.mp4"));
        assert_eq!(to("Moby Dick.epub").0, root.join("Books/Moby Dick.epub"));
        // A disc image many systems take is left for the owner to place.
        assert_eq!(
            to("Game (Disc 1).chd").0,
            root.join("Downloads/Game (Disc 1).chd")
        );
        assert_eq!(to("notes.xyz").0, root.join("Downloads/notes.xyz"));
        assert_eq!(
            to("SNES/Chrono Trigger (USA).cht").0,
            root.join("Cheats/SNES/Chrono Trigger (USA).cht")
        );
    }

    #[test]
    fn a_file_sent_to_a_folder_lands_there_and_never_outside_the_card() {
        let root = Path::new("/card");
        let (dest, landed) = place(root, "dir:Roms/Hacks", "Set/a.bin", 10).unwrap();
        assert_eq!(dest, root.join("Roms/Hacks/Set/a.bin"));
        assert_eq!(landed, Landed::File("Roms/Hacks/Set/a.bin".into()));
        assert_eq!(
            place(root, "dir:", "top.txt", 10).unwrap().0,
            root.join("top.txt")
        );
        // Right in a system's folder is a game for its shelf.
        let (_, landed) = place(root, "dir:Games/SNES", "Mario.sfc", 10).unwrap();
        assert_eq!(landed, Landed::Game(Platform::Snes, "Mario.sfc".into()));
        assert!(place(root, "dir:..", "a.txt", 10).is_err());
        assert!(place(root, "dir:Music", "../a.txt", 10).is_err());
        assert!(place(root, "dir:Music", ".hidden/a.txt", 10).is_err());
        assert!(place(root, "dir:Music", "", 10).is_err());
        assert!(place(root, SORT, "a\\..\\b.txt", 10).is_err());
    }

    #[test]
    fn the_folders_a_phone_walks_name_their_system_and_skip_the_hidden() {
        let d = tempfile::tempdir().unwrap();
        for dir in ["Games/GBA", "Games/Mine", "Music", ".Trash"] {
            std::fs::create_dir_all(d.path().join(dir)).unwrap();
        }
        let top = folders(d.path(), Path::new(""));
        assert!(
            top.contains("{\"name\":\"Games\",\"system\":null}"),
            "{top}"
        );
        assert!(!top.contains("Trash"));
        let games = folders(d.path(), Path::new("Games"));
        assert!(games.starts_with("{\"path\":\"Games\",\"folders\":[{\"name\":\"GBA\",\"system\":\"Game Boy Advance\"},{\"name\":\"Mine\",\"system\":null}]"), "{games}");
        assert_eq!(json_string("a\"b\\c\n"), "\"a\\\"b\\\\c\\u000a\"");
    }

    #[test]
    fn the_page_offers_every_system_and_every_kind() {
        let page = page();
        assert!(!page.contains("{SYSTEMS}") && !page.contains("{BEZEL}"));
        assert!(page.contains("value=\"GBA\""));
        assert!(page.contains(BEZEL) && page.contains(WALLPAPER));
        // Nothing is fetched from elsewhere.
        assert!(!page.contains("https://"));
    }

    #[test]
    fn a_bezel_sent_over_http_lands_whole() {
        let d = tempfile::tempdir().unwrap();
        let up = Upload::start(d.path()).unwrap();
        let png = b"\x89PNG fake bezel bytes";
        let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, up.port)).unwrap();
        write!(
            s,
            "PUT /upload?to=bezel%3AGBA&name=My%20Frame.png HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
            png.len()
        )
        .unwrap();
        s.write_all(png).unwrap();
        let mut answer = String::new();
        s.read_to_string(&mut answer).unwrap();
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        let got = std::fs::read(d.path().join("Bezels/GBA/My Frame.png")).unwrap();
        assert_eq!(got, png);
        let mut landed = Vec::new();
        for _ in 0..50 {
            landed.extend(up.landed());
            if !landed.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            landed,
            [Landed::Bezel(Platform::Gba, "My Frame.png".into())]
        );
    }

    #[test]
    fn a_folder_made_and_a_song_sorted_over_http_land_on_the_card() {
        let d = tempfile::tempdir().unwrap();
        let up = Upload::start(d.path()).unwrap();
        let ask = |head: &str, body: &[u8]| {
            let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, up.port)).unwrap();
            write!(
                s,
                "{head} HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
                body.len()
            )
            .unwrap();
            s.write_all(body).unwrap();
            let mut answer = String::new();
            s.read_to_string(&mut answer).unwrap();
            answer
        };
        assert!(ask("POST /folder?path=Saves%2FMine", b"").starts_with("HTTP/1.1 200"));
        assert!(d.path().join("Saves/Mine").is_dir());
        assert!(ask("POST /folder?path=..%2Fout", b"").starts_with("HTTP/1.1 400"));
        let answer = ask(
            "PUT /upload?to=sort&name=Album%2FSong.mp3",
            b"ID3 fake song",
        );
        assert!(answer.ends_with("Saved in Music/Album"), "{answer}");
        assert_eq!(
            std::fs::read(d.path().join("Music/Album/Song.mp3")).unwrap(),
            b"ID3 fake song"
        );
        let walked = ask("GET /folders?path=Saves", b"");
        assert!(walked.contains("\"name\":\"Mine\""), "{walked}");
    }

    #[test]
    fn cores_endpoint_lists_and_removes_custom_cores_and_page_has_core_section() {
        let html = page();
        assert!(html.contains("data-kind=\"core\""));
        assert!(html.contains("/core/github/inspect"));
        assert!(!html.contains("https://"));

        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("Cores")).unwrap();
        std::fs::write(d.path().join("Cores/test_libretro.so"), b"fake").unwrap();
        slot_store::upsert_custom_core(
            d.path(),
            slot_store::CustomCore {
                id: "test".into(),
                name: "TestCore".into(),
                file: "test_libretro.so".into(),
                platforms: vec![Platform::Gba],
                repo: Some("someone/testcore".into()),
                tag: Some("v1.0".into()),
                sha256: "abc".into(),
            },
        )
        .unwrap();

        let up = Upload::start(d.path()).unwrap();
        let ask = |head: &str| {
            let mut s = TcpStream::connect((Ipv4Addr::LOCALHOST, up.port)).unwrap();
            write!(s, "{head} HTTP/1.1\r\nContent-Length: 0\r\n\r\n").unwrap();
            let mut answer = String::new();
            s.read_to_string(&mut answer).unwrap();
            answer
        };
        let list = ask("GET /cores");
        assert!(list.starts_with("HTTP/1.1 200"), "{list}");
        assert!(list.contains("\"name\":\"TestCore\""), "{list}");
        assert!(list.contains("\"key\":\"GBA\""), "{list}");

        let rm = ask("POST /core/remove?id=test");
        assert!(rm.starts_with("HTTP/1.1 200"), "{rm}");
        assert!(!d.path().join("Cores/test_libretro.so").exists());
        assert!(slot_store::read_custom_cores(d.path()).is_empty());
    }
}
