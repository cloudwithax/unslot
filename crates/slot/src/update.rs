//! Updates for unslot and for the BaseOS under it, from their GitHub releases.
//!
//! Each is downloaded to the card's root, and restarting puts it in. BaseOS writes a `.bosupd` to
//! its spare rootfs and boots that on trial. unslot's comes as `unslot-<version>.pak`, which
//! System/launch_frontend.sh checks is signed by unslot (see `pak`) before it installs the
//! `MinUI.zip` inside: that replaces System/, and the launcher gives the new one three starts to
//! draw a frame before it puts the old one back. `confirm` is how a start says it drew one.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use crate::json;
use crate::update_server::{self, Server};

pub const REPO: &str = "cloudwithax/unslot";
/// unslot's own BaseOS, never upstream's: upstream's from 1.7.1 on opens only FAT32 and exFAT, and
/// stops at WRONG CARD FORMAT on the ext4 cards unslot's images make.
pub const BASEOS_REPO: &str = "cloudwithax/BaseOS";
/// Each release's checksums, as `sha256sum` writes them.
pub const SUMS: &str = "SHA256SUMS";
const UPDATE_DIR: &str = ".unslot-update";
const VERSION_FILE: &str = "System/version";
/// The custom update server's address, under UPDATE_DIR. Without one, updates are official.
const SERVER_FILE: &str = "server";
/// The note of the pack fetched from the custom server, which may go in without unslot's
/// signature. Any other unsigned pack still may not.
const APPROVED_FILE: &str = "custom-pak";
/// Left by `unpack` for a custom server's pack, naming it. The launcher moves it into the System
/// that pack installs, so it goes when that System does.
const FROM_FILE: &str = "from-server";
const INSTALLED_FROM_FILE: &str = "System/from-server";

/// Whether this build was made with UNSLOT_DEV set: a development build, which says so in the
/// footer and is not taken for a release.
pub const DEV: bool = match option_env!("UNSLOT_DEV") {
    Some(v) => !v.is_empty(),
    None => false,
};

fn read_trimmed(path: &Path) -> Option<String> {
    let text = std::fs::read_to_string(path).ok()?;
    Some(text.trim().to_string()).filter(|t| !t.is_empty())
}

/// The custom update server on the card, if there is one.
fn server(root: &Path) -> Option<Server> {
    Server::parse(&read_trimmed(&root.join(UPDATE_DIR).join(SERVER_FILE))?).ok()
}

/// Updates come from `server` from now on, or from unslot's own releases without one. A pack
/// fetched from the last custom server and not yet installed goes with it.
fn set_server(root: &Path, server: Option<&Server>) -> std::io::Result<()> {
    let dir = root.join(UPDATE_DIR);
    let file = dir.join(SERVER_FILE);
    match server {
        Some(s) => {
            std::fs::create_dir_all(&dir)?;
            std::fs::write(file, format!("{}\n", s.url()))?;
        }
        None if file.exists() => std::fs::remove_file(file)?,
        None => {}
    }
    for pak in packs(root) {
        if approved(root, &pak) {
            std::fs::remove_file(pak)?;
        }
    }
    let _ = std::fs::remove_file(dir.join(APPROVED_FILE));
    Ok(())
}

/// Whether the pack at `path` is the one fetched from the custom server.
fn approved(root: &Path, path: &Path) -> bool {
    std::fs::read(root.join(UPDATE_DIR).join(APPROVED_FILE))
        .is_ok_and(|a| crate::pak::note_of(path).is_some_and(|n| n == a))
}

/// The packs at the card's root that System/launch_frontend.sh would choose from.
fn packs(root: &Path) -> Vec<PathBuf> {
    let named = crate::pak::file_name("*");
    let (start, end) = named.split_once('*').unwrap_or((&named, ""));
    std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            e.file_name()
                .to_str()
                .is_some_and(|n| n.starts_with(start) && n.ends_with(end))
        })
        .map(|e| e.path())
        .collect()
}

/// Unpacks the pack at the card's root for the launcher: one unslot signed, or the one fetched
/// from the custom server, which it leaves a note of for the System that goes in.
pub fn unpack(pak: &Path, out: &Path, key: &[u8; 32]) -> Result<String, String> {
    let root = pak.parent().unwrap_or(Path::new("."));
    let dir = root.join(UPDATE_DIR);
    let note = std::fs::read(dir.join(APPROVED_FILE)).ok();
    let version = crate::pak::unpack(pak, out, key, note.as_deref())?;
    let _ = std::fs::remove_file(dir.join(FROM_FILE));
    if let (true, Some(server)) = (approved(root, pak), server(root)) {
        std::fs::write(dir.join(FROM_FILE), format!("{}\n", server.url()))
            .map_err(|e| e.to_string())?;
    }
    Ok(version)
}

/// Marks the System folder an update put in as having started, so it is kept.
pub fn confirm(root: &Path) {
    let dir = root.join(UPDATE_DIR);
    if std::fs::remove_file(dir.join("trial")).is_ok() {
        let _ = std::fs::remove_dir_all(dir.join("System.old"));
        eprintln!("slot: update: this System came up, so the one it replaced is gone");
    }
}

/// The release this System came from, which the release writes beside slot.
pub fn installed_version(root: &Path) -> Option<String> {
    std::fs::read_to_string(root.join(VERSION_FILE))
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

/// Whether `latest` is later than `current`, each as `v1.2.3` or `1.2.3`. A current version
/// that is not a release's, a build off a branch say, is behind any release.
pub fn newer(latest: &str, current: &str) -> bool {
    match (numbers(latest), numbers(current)) {
        (Some(l), Some(c)) => l > c,
        (Some(_), None) => true,
        (None, _) => false,
    }
}

fn numbers(version: &str) -> Option<Vec<u64>> {
    let core = version
        .trim()
        .trim_start_matches('v')
        .split(['-', '+'])
        .next()?;
    core.split('.').map(|p| p.parse().ok()).collect()
}

/// Whether a BaseOS version is one of unslot's own: upstream's it is built from, and a fourth
/// number, as 1.7.2.1. Upstream's have three.
fn own_baseos(version: &str) -> bool {
    numbers(version).is_some_and(|n| n.len() == 4)
}

/// Renames every `.bosupd` at the card's root that is not unslot's own BaseOS to `.bad`, so BaseOS
/// does not install it at the next start, and removes one half downloaded. unslot before 2.22 fetched upstream's without asking.
pub fn refuse_upstream_baseos(root: &Path) {
    for path in std::fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
    {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        // A `.part` may still be coming in, for a slot that has since been reloaded.
        let whole = name.strip_suffix(".part");
        let Some(stem) = whole.unwrap_or(&name).strip_suffix(".bosupd") else {
            continue;
        };
        if own_baseos(stem.rsplit('-').next().unwrap_or_default()) || !path.is_file() {
            continue;
        }
        let mut bad = path.clone().into_os_string();
        bad.push(".bad");
        let done = match whole {
            Some(_) => std::fs::remove_file(&path),
            None => std::fs::rename(&path, &bad),
        };
        match done {
            Ok(()) => eprintln!("slot: updates: {name} is not unslot's BaseOS; set aside"),
            Err(e) => eprintln!("slot: updates: {name} could not be set aside: {e}"),
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Asset {
    pub name: String,
    pub url: String,
    pub size: u64,
    pub sha256: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Release {
    pub tag: String,
    /// What the release's author wrote about it, in markdown.
    pub body: String,
    pub assets: Vec<Asset>,
}

/// A release from GitHub's `releases/latest`. Each asset is read from its download URL, whose
/// last part is its name, with the size and optional SHA-256 digest listed ahead of it.
pub fn parse_release(text: &str) -> Option<Release> {
    let tag = json::string(text, "tag_name")?;
    const KEY: &str = "\"browser_download_url\"";
    let mut assets = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(KEY) {
        let (before, after) = rest.split_at(at);
        let scope = before.rfind("\"assets\"").map_or(before, |i| &before[i..]);
        let url = json::string(after, "browser_download_url")?;
        let size = scope
            .rfind("\"size\"")
            .and_then(|i| json::number(&scope[i..], "size"))
            .unwrap_or(0);
        let sha256 = scope
            .rfind("\"digest\"")
            .and_then(|i| json::string(&scope[i..], "digest"))
            .and_then(|d| {
                let hex = d.strip_prefix("sha256:")?;
                (hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
                    .then(|| hex.to_ascii_lowercase())
            });
        assets.push(Asset {
            name: url.rsplit('/').next()?.to_string(),
            url,
            size,
            sha256,
        });
        rest = &after[KEY.len()..];
    }
    let body = json::string(text, "body").unwrap_or_default();
    Some(Release { tag, body, assets })
}

/// The checksum `sha256sum` gave `name`, whether listed bare or under a directory prefix
/// (such as BaseOS's `rgcubexx/baseos-rgcubexx-1.5.4.bosupd`).
pub fn parse_sums(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (sum, file) = line.trim().split_once(char::is_whitespace)?;
        let file = file.trim().trim_start_matches('*');
        if file == name || file.rsplit(['/', '\\']).next() == Some(name) {
            Some(sum.to_ascii_lowercase())
        } else {
            None
        }
    })
}

#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Part {
    Unslot,
    BaseOs,
}

impl Part {
    pub fn name(self) -> &'static str {
        match self {
            Part::Unslot => "unslot",
            Part::BaseOs => "BaseOS",
        }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub enum Stage {
    #[default]
    Unchecked,
    Checking,
    UpToDate,
    /// A later release, by its version.
    Available(String),
    Downloading(String, u8),
    /// All of it is in, and is being checked and put where BaseOS looks for it.
    Verifying(String),
    /// Downloaded and where BaseOS will find it at the next start.
    Ready(String),
}

impl Stage {
    /// Whether a download is under way, from its first byte until it is ready or has failed.
    pub fn fetching(&self) -> bool {
        matches!(self, Stage::Downloading(..) | Stage::Verifying(_))
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Track {
    pub current: Option<String>,
    pub stage: Stage,
    /// The notes of the release found, in markdown, once one is.
    pub notes: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct UpdatesView {
    pub unslot: Track,
    /// None when slot is not running on BaseOS.
    pub baseos: Option<Track>,
    pub error: Option<String>,
    /// Where unslot's updates come from, if not its own releases.
    pub server: Option<Server>,
    /// The official release found takes the place of a custom or development build, and is no
    /// newer than it.
    pub going_back: bool,
    pub ask: Option<Ask>,
}

/// A change of update server under way.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Ask {
    /// Seeing whether it is a repository with a release for this device.
    Trying(Server),
    /// It is, of this version; whether to change to it is asked.
    Custom(Server, String),
    /// Whether to go back to unslot's own releases is asked.
    Official,
}

impl UpdatesView {
    pub fn track(&self, part: Part) -> Option<&Track> {
        match part {
            Part::Unslot => Some(&self.unslot),
            Part::BaseOs => self.baseos.as_ref(),
        }
    }

    fn track_mut(&mut self, part: Part) -> Option<&mut Track> {
        match part {
            Part::Unslot => Some(&mut self.unslot),
            Part::BaseOs => self.baseos.as_mut(),
        }
    }

    pub fn parts(&self) -> Vec<Part> {
        let mut parts = vec![Part::Unslot];
        if self.baseos.is_some() {
            parts.push(Part::BaseOs);
        }
        parts
    }
}

/// The BaseOS slot runs on, from /etc/baseos-release.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct BaseOs {
    pub version: String,
    /// The model its releases are built per, `rg35xxsp` say.
    pub target: String,
}

/// Fetching, as the worker does it.
pub trait UpdateBackend: Send {
    fn get(&mut self, url: &str) -> Result<String, String>;
    /// Downloads `url` to `dest`, refusing it unless it has the checksum, and says how many
    /// bytes have come as they come.
    fn fetch(
        &mut self,
        url: &str,
        sha256: &str,
        dest: &Path,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), String>;

    /// The key unslot's packs are signed with.
    fn release_key(&self) -> [u8; 32] {
        crate::pak::RELEASE_KEY
    }
}

enum Job {
    Check,
    Download(Part),
    Try(Server),
    Use(Option<Server>),
}

/// The handle the app keeps.
pub struct Updates {
    jobs: Sender<Job>,
    view: Arc<Mutex<UpdatesView>>,
}

impl Updates {
    pub fn spawn(backend: Box<dyn UpdateBackend>, root: &Path, baseos: Option<BaseOs>) -> Updates {
        refuse_upstream_baseos(root);
        let (jobs, rx) = channel();
        let view = Arc::new(Mutex::new(UpdatesView {
            unslot: Track {
                current: installed_version(root),
                stage: Stage::Unchecked,
                notes: None,
            },
            baseos: baseos.as_ref().map(|b| Track {
                current: Some(b.version.clone()),
                stage: Stage::Unchecked,
                notes: None,
            }),
            server: server(root),
            ..UpdatesView::default()
        }));
        let shared = view.clone();
        let root = root.to_path_buf();
        let spawned = std::thread::Builder::new()
            .name("slot-updates".into())
            .spawn(move || work(backend, root, baseos, rx, shared));
        if let Err(e) = spawned {
            eprintln!("slot: updates: {e}");
        }
        Updates { jobs, view }
    }

    /// The updater for this build: GitHub through curl on the device, pretend releases anywhere
    /// else.
    pub fn for_card(root: &Path) -> Updates {
        let (backend, baseos) = backend(root);
        Updates::spawn(backend, root, baseos)
    }

    pub fn check(&self) {
        let _ = self.jobs.send(Job::Check);
    }

    pub fn download(&self, part: Part) {
        let _ = self.jobs.send(Job::Download(part));
    }

    /// Looks for a release on `server`, then asks whether to change to it.
    pub fn try_server(&self, server: Server) {
        self.ask(Some(Ask::Trying(server.clone())));
        let _ = self.jobs.send(Job::Try(server));
    }

    pub fn ask(&self, ask: Option<Ask>) {
        self.view.lock().unwrap_or_else(|e| e.into_inner()).ask = ask;
    }

    /// Changes to `server`, or to unslot's own releases without one, and looks there.
    pub fn use_server(&self, server: Option<Server>) {
        self.ask(None);
        let _ = self.jobs.send(Job::Use(server));
        self.check();
    }

    pub fn view(&self) -> UpdatesView {
        self.view.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

/// What a check found for one part: its latest release's file, and the checksum to hold it to.
struct Found {
    version: String,
    notes: String,
    asset: Asset,
    sha256: String,
}

fn work(
    mut backend: Box<dyn UpdateBackend>,
    root: PathBuf,
    baseos: Option<BaseOs>,
    jobs: Receiver<Job>,
    view: Arc<Mutex<UpdatesView>>,
) {
    let set = |f: &mut dyn FnMut(&mut UpdatesView)| {
        f(&mut view.lock().unwrap_or_else(|e| e.into_inner()))
    };
    let mut found: Vec<(Part, Found)> = Vec::new();
    while let Ok(job) = jobs.recv() {
        let server = server(&root);
        match job {
            Job::Try(tried) => {
                let looked = look(&mut *backend, Part::Unslot, None, Some(&tried));
                set(&mut |v| {
                    // Backing out while it looked leaves nothing to answer.
                    if v.ask != Some(Ask::Trying(tried.clone())) {
                        return;
                    }
                    (v.ask, v.error) = match &looked {
                        Ok(f) => (Some(Ask::Custom(tried.clone(), f.version.clone())), None),
                        Err(e) => (None, Some(format!("{}: {e}", tried.label()))),
                    };
                });
            }
            Job::Use(chosen) => {
                let done = set_server(&root, chosen.as_ref());
                found.retain(|(p, _)| *p != Part::Unslot);
                set(&mut |v| {
                    v.error = done.as_ref().err().map(|e| e.to_string());
                    v.server = self::server(&root);
                    v.going_back = false;
                    v.unslot.stage = Stage::Unchecked;
                });
            }
            Job::Check => {
                let parts = view.lock().unwrap_or_else(|e| e.into_inner()).parts();
                set(&mut |v| {
                    v.error = None;
                    for part in &parts {
                        if let Some(t) = v.track_mut(*part) {
                            t.stage = Stage::Checking;
                        }
                    }
                });
                for part in parts {
                    let custom = server.as_ref().filter(|_| part == Part::Unslot);
                    let looked = look(&mut *backend, part, baseos.as_ref(), custom);
                    let from = read_trimmed(&root.join(INSTALLED_FROM_FILE));
                    found.retain(|(p, _)| *p != part);
                    set(&mut |v| {
                        let error = match &looked {
                            Err(e) => Some(format!("{}: {e}", part.name())),
                            Ok(_) => None,
                        };
                        let Some(t) = v.track_mut(part) else {
                            return;
                        };
                        let current = t.current.clone().unwrap_or_default();
                        // Another server's builds need not be numbered higher, and neither need
                        // the release that takes the place of one.
                        let offered = |f: &Found| match custom {
                            Some(s) => f.version != current || from != Some(s.url()),
                            None => {
                                newer(&f.version, &current)
                                    || (part == Part::Unslot && (DEV || from.is_some()))
                            }
                        };
                        let fetched = |f: &Found| {
                            let file = root.join(&f.asset.name);
                            file.exists() && (custom.is_none() || approved(&root, &file))
                        };
                        t.stage = match &looked {
                            Ok(f) if fetched(f) => Stage::Ready(f.version.clone()),
                            Ok(f) if offered(f) => Stage::Available(f.version.clone()),
                            Ok(_) => Stage::UpToDate,
                            Err(_) => Stage::Unchecked,
                        };
                        t.notes = match (&looked, &t.stage) {
                            (Ok(f), Stage::Available(_) | Stage::Ready(_)) => {
                                Some(f.notes.clone()).filter(|n| !n.trim().is_empty())
                            }
                            _ => None,
                        };
                        if part == Part::Unslot {
                            v.going_back = custom.is_none()
                                && looked
                                    .as_ref()
                                    .is_ok_and(|f| offered(f) && !newer(&f.version, &current));
                        }
                        v.error = v.error.take().or(error);
                    });
                    if let Err(e) = &looked {
                        eprintln!("slot: updates: {}: {e}", part.name());
                    }
                    if let Ok(f) = looked {
                        found.push((part, f));
                    }
                }
            }
            Job::Download(part) => {
                let Some((_, f)) = found.iter().find(|(p, _)| *p == part) else {
                    continue;
                };
                let version = f.version.clone();
                let dest = root.join(&f.asset.name);
                set(&mut |v| {
                    v.error = None;
                    if let Some(t) = v.track_mut(part) {
                        t.stage = Stage::Downloading(version.clone(), 0);
                    }
                });
                let size = f.asset.size.max(1);
                let mut most = 0;
                let fetched = backend.fetch(&f.asset.url, &f.sha256, &dest, &mut |bytes| {
                    // A file moved into place or started again reads as fewer bytes; the
                    // download has not gone back.
                    most = most.max(bytes);
                    let stage = match most >= size && f.asset.size > 0 {
                        true => Stage::Verifying(version.clone()),
                        false => Stage::Downloading(
                            version.clone(),
                            (most.saturating_mul(100) / size).min(100) as u8,
                        ),
                    };
                    set(&mut |v| {
                        if let Some(t) = v.track_mut(part) {
                            t.stage = stage.clone();
                        }
                    });
                });
                if fetched.is_ok() {
                    set(&mut |v| {
                        if let Some(t) = v.track_mut(part) {
                            t.stage = Stage::Verifying(version.clone());
                        }
                    });
                }
                // A pack is only kept if unslot signed it, or the custom server gave it, as the
                // launcher will not install it else. The launcher picks one of the packs there,
                // so this leaves it no other.
                let fetched = fetched.and_then(|()| match part {
                    Part::Unslot => keep(&root, &dest, &backend.release_key(), server.is_some())
                        .inspect_err(|_| {
                            let _ = std::fs::remove_file(&dest);
                        }),
                    Part::BaseOs => Ok(()),
                });
                // Kept for when this version first starts, which is offline.
                if fetched.is_ok() && part == Part::Unslot {
                    if let Err(e) = crate::release_notes::cache(&root, &version, &f.notes) {
                        eprintln!("slot: updates: release notes: {e}");
                    }
                }
                if let Err(e) = &fetched {
                    eprintln!("slot: updates: {} {version}: {e}", part.name());
                }
                set(&mut |v| {
                    if let Some(t) = v.track_mut(part) {
                        t.stage = match fetched {
                            Ok(()) => Stage::Ready(version.clone()),
                            Err(_) => Stage::Available(version.clone()),
                        };
                    }
                    if let Err(e) = &fetched {
                        v.error = Some(format!("{}: {e}", part.name()));
                    }
                });
            }
        }
    }
}

/// Checks the pack just fetched to `dest` and makes it the one that installs.
fn keep(root: &Path, dest: &Path, key: &[u8; 32], custom: bool) -> Result<(), String> {
    let note = match custom {
        true => Some(crate::pak::note_of(dest).ok_or("this is not an unslot pack")?),
        false => None,
    };
    crate::pak::check_file(dest, key, note.as_deref())?;
    let dir = root.join(UPDATE_DIR);
    let file = dir.join(APPROVED_FILE);
    let noted = match note {
        Some(note) => std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(file, note)),
        None if file.exists() => std::fs::remove_file(file),
        None => Ok(()),
    };
    noted.map_err(|e| e.to_string())?;
    for pak in packs(root) {
        if pak != dest {
            std::fs::remove_file(pak).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

/// The newest release on `server`.
fn custom_release(backend: &mut dyn UpdateBackend, server: &Server) -> Result<Release, String> {
    let mut why = String::new();
    for url in server.listings() {
        match backend.get(&url).and_then(|t| update_server::newest(&t)) {
            Ok(Some(release)) => return Ok(release),
            Ok(None) => return Err("there is no release yet".into()),
            Err(e) => why = e,
        }
    }
    Err(why)
}

/// Finds `part`'s latest release, on `server` if one is given, its file for this device, and that
/// file's checksum.
fn look(
    backend: &mut dyn UpdateBackend,
    part: Part,
    baseos: Option<&BaseOs>,
    server: Option<&Server>,
) -> Result<Found, String> {
    let repo = match part {
        Part::Unslot => REPO,
        Part::BaseOs => BASEOS_REPO,
    };
    let release = match server {
        Some(server) => custom_release(backend, server)?,
        None => {
            let listing = backend.get(&format!(
                "https://api.github.com/repos/{repo}/releases/latest"
            ))?;
            parse_release(&listing).ok_or("GitHub's answer could not be read")?
        }
    };
    if part == Part::BaseOs && !own_baseos(&release.tag) {
        return Err(format!("{} is not unslot's BaseOS", release.tag));
    }
    let name = match (part, baseos) {
        (Part::Unslot, _) => crate::pak::file_name(&release.tag),
        (Part::BaseOs, Some(b)) => format!(
            "baseos-{}-{}.bosupd",
            b.target,
            release.tag.trim_start_matches('v')
        ),
        (Part::BaseOs, None) => return Err("not running on BaseOS".into()),
    };
    let tag = &release.tag;
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == name)
        .ok_or_else(|| format!("{tag} has no {name}"))?
        .clone();
    let sha256 = match release.assets.iter().find(|a| a.name == SUMS) {
        Some(sums) => match backend.get(&sums.url) {
            Ok(text) => parse_sums(&text, &name)
                .or_else(|| asset.sha256.clone())
                .ok_or_else(|| format!("{name} has no checksum"))?,
            Err(e) => asset.sha256.clone().ok_or(e)?,
        },
        None => asset
            .sha256
            .clone()
            .ok_or_else(|| format!("{tag} has no checksums"))?,
    };
    Ok(Found {
        version: release.tag.clone(),
        notes: release.body.clone(),
        asset,
        sha256,
    })
}

pub(crate) fn backend(root: &Path) -> (Box<dyn UpdateBackend>, Option<BaseOs>) {
    #[cfg(all(feature = "device", unix))]
    {
        let baseos = crate::baseos::var("BASEOS_VERSION")
            .zip(crate::baseos::var("BASEOS_TARGET"))
            .map(|(version, target)| BaseOs { version, target });
        (Box::new(device::DeviceUpdates::new(root)), baseos)
    }
    #[cfg(not(all(feature = "device", unix)))]
    {
        let _ = root;
        (Box::new(SimUpdates), Some(SimUpdates::baseos()))
    }
}

/// Pretend releases for the desktop and the tests: unslot `UNSLOT` and BaseOS `BASEOS`, which a
/// device on `SimUpdates::baseos` has not got yet.
pub struct SimUpdates;

impl SimUpdates {
    pub const UNSLOT: &'static str = "v2.17.0";
    pub const BASEOS: &'static str = "v1.5.0.1";
    pub const TARGET: &'static str = "rg35xxsp";
    /// What every custom server has, signed by someone else, but for one named `empty`, which
    /// has no releases.
    pub const CUSTOM: &'static str = "v2.18.0-dev.1";
    /// What both pretend releases say about themselves, as GitHub would send it in JSON.
    pub const NOTES: &'static str = r"## Fixed

- A **pretend** release";

    pub fn baseos() -> BaseOs {
        BaseOs {
            version: "1.4.0".into(),
            target: SimUpdates::TARGET.into(),
        }
    }

    fn listing(repo: &str, tag: &str, file: &str) -> String {
        let url = |name: &str| format!("https://github.com/{repo}/releases/download/{tag}/{name}");
        format!(
            r#"{{"tag_name": "{tag}", "body": "{}", "assets": [{{"name": "{file}", "size": 4096, "browser_download_url": "{}"}}, {{"name": "{SUMS}", "size": 90, "browser_download_url": "{}"}}]}}"#,
            SimUpdates::NOTES,
            url(file),
            url(SUMS)
        )
    }
}

impl UpdateBackend for SimUpdates {
    fn get(&mut self, url: &str) -> Result<String, String> {
        let bosupd = format!(
            "baseos-{}-{}.bosupd",
            SimUpdates::TARGET,
            SimUpdates::BASEOS.trim_start_matches('v')
        );
        Ok(match url {
            u if u.ends_with(SUMS) => format!(
                "{0}  {1}\n{0}  {2}\n{3}  {bosupd}\n",
                "a".repeat(64),
                crate::pak::file_name(SimUpdates::UNSLOT),
                crate::pak::file_name(SimUpdates::CUSTOM),
                "b".repeat(64)
            ),
            u if u.contains(BASEOS_REPO) => {
                SimUpdates::listing(BASEOS_REPO, SimUpdates::BASEOS, &bosupd)
            }
            u if u.contains("/empty/") => "[]".into(),
            u if !u.contains(REPO) => format!(
                "[{}]",
                SimUpdates::listing(
                    "dev/unslot",
                    SimUpdates::CUSTOM,
                    &crate::pak::file_name(SimUpdates::CUSTOM),
                )
                .replace('\r', "")
                .replace('\n', "\\n")
            ),
            _ => SimUpdates::listing(
                REPO,
                SimUpdates::UNSLOT,
                &crate::pak::file_name(SimUpdates::UNSLOT),
            ),
        })
    }

    fn fetch(
        &mut self,
        _: &str,
        _: &str,
        dest: &Path,
        progress: &mut dyn FnMut(u64),
    ) -> Result<(), String> {
        progress(2048);
        let pack = |version, seed| crate::pak::build::pack(version, b"pretend", seed, |_| {});
        let pretend = match dest.extension().is_some_and(|e| e == "pak") {
            true if dest.ends_with(crate::pak::file_name(SimUpdates::CUSTOM)) => {
                pack(SimUpdates::CUSTOM, [9; 32])
            }
            true => pack(SimUpdates::UNSLOT, crate::pak::build::TEST_SEED),
            false => b"pretend".to_vec(),
        };
        std::fs::write(dest, pretend).map_err(|e| e.to_string())
    }

    fn release_key(&self) -> [u8; 32] {
        crate::pak::build::test_key()
    }
}

#[cfg(all(feature = "device", unix))]
mod device {
    use std::io::Read;
    use std::path::{Path, PathBuf};
    use std::process::{Command, Stdio};
    use std::time::Duration;

    use super::UpdateBackend;

    pub struct DeviceUpdates {
        script: PathBuf,
    }

    impl DeviceUpdates {
        pub fn new(root: &Path) -> DeviceUpdates {
            DeviceUpdates {
                script: root.join("System/slotupdate.sh"),
            }
        }
    }

    fn complaint(stderr: &[u8]) -> String {
        String::from_utf8_lossy(stderr)
            .lines()
            .last()
            .unwrap_or("failed")
            .to_string()
    }

    impl UpdateBackend for DeviceUpdates {
        fn get(&mut self, url: &str) -> Result<String, String> {
            let out = Command::new("/bin/sh")
                .arg(&self.script)
                .args(["get", url])
                .stdin(Stdio::null())
                .output()
                .map_err(|e| e.to_string())?;
            match out.status.success() {
                true => Ok(String::from_utf8_lossy(&out.stdout).into_owned()),
                false => Err(complaint(&out.stderr)),
            }
        }

        fn fetch(
            &mut self,
            url: &str,
            sha256: &str,
            dest: &Path,
            progress: &mut dyn FnMut(u64),
        ) -> Result<(), String> {
            let mut child = Command::new("/bin/sh")
                .arg(&self.script)
                .args(["fetch", url, sha256])
                .arg(dest)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn()
                .map_err(|e| e.to_string())?;
            let mut part = dest.as_os_str().to_owned();
            part.push(".part");
            let status = loop {
                if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
                    break status;
                }
                // Checked, the script moves the `.part` to `dest`, then syncs the card.
                let landed = std::fs::metadata(&part).or_else(|_| std::fs::metadata(dest));
                progress(landed.map_or(0, |m| m.len()));
                std::thread::sleep(Duration::from_millis(250));
            };
            let mut stderr = Vec::new();
            if let Some(mut pipe) = child.stderr.take() {
                let _ = pipe.read_to_end(&mut stderr);
            }
            match status.success() {
                true => Ok(()),
                false => Err(complaint(&stderr)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn versions_compare_by_their_numbers() {
        assert!(newer("v2.1.0", "v2.0.9"));
        assert!(newer("v2.10.0", "v2.9.0"), "10 was read as text");
        assert!(newer("1.5.0", "1.4.0"));
        assert!(!newer("v2.0.0", "v2.0.0"));
        assert!(!newer("v2.0.0", "v2.1.0"));
        assert!(
            !newer("v2.0.0", "v2.0.0-3-gabc1234"),
            "a build past a tag is not behind it"
        );
        assert!(
            newer("v2.0.0", "abc1234"),
            "a build off no tag is behind any release"
        );
        assert!(!newer("nightly", "v1.0.0"));
    }

    #[test]
    fn a_github_release_reads_into_its_tag_and_files() {
        // Trimmed from a real `releases/latest`, uploader and all.
        let digest = "723c3b85ec1ded868aab20eec647863ced0dd8c966a1091d748e4bfe6da0ce55";
        let json = format!(
            r#"{{"url":"https://api.github.com/repos/pvaibhav/BaseOS/releases/1","tag_name":"v1.5.4","name":"v1.5.4","assets":[
            {{"url":"https://api.github.com/repos/pvaibhav/BaseOS/releases/assets/1","id":1,"name":"baseos-rgcubexx-1.5.4.bosupd","uploader":{{"login":"pvaibhav","id":9}},"content_type":"application/octet-stream","state":"uploaded","size":62935040,"digest":"sha256:{digest}","download_count":3,"browser_download_url":"https://github.com/pvaibhav/BaseOS/releases/download/v1.5.4/baseos-rgcubexx-1.5.4.bosupd"}},
            {{"url":"https://api.github.com/repos/pvaibhav/BaseOS/releases/assets/2","id":2,"name":"SHA256SUMS","size":2267,"digest":"sha256:ab","browser_download_url":"https://github.com/pvaibhav/BaseOS/releases/download/v1.5.4/SHA256SUMS"}}
        ],"body":"Notes with a \"size\": 5 in them"}}"#
        );
        let r = parse_release(&json).unwrap();
        assert_eq!(r.tag, "v1.5.4");
        assert_eq!(
            r.assets,
            [
                Asset {
                    name: "baseos-rgcubexx-1.5.4.bosupd".into(),
                    url: "https://github.com/pvaibhav/BaseOS/releases/download/v1.5.4/baseos-rgcubexx-1.5.4.bosupd".into(),
                    size: 62935040,
                    sha256: Some(digest.into()),
                },
                Asset {
                    name: "SHA256SUMS".into(),
                    url: "https://github.com/pvaibhav/BaseOS/releases/download/v1.5.4/SHA256SUMS".into(),
                    size: 2267,
                    sha256: None,
                },
            ]
        );
    }

    #[test]
    fn a_checksum_is_found_by_its_file() {
        let sums = concat!(
            "AB12  baseos-rgsp-1.4.0.bosupd\n",
            "cd34 *MinUI.zip\n",
            "EF56  rgcubexx/baseos-rgcubexx-1.5.4.bosupd\r\n",
            "  789a  *./rg35xxsp/baseos-rg35xxsp-1.5.4.bosupd\n",
            "9999  other-baseos-rgcubexx-1.5.4.bosupd\n",
        );
        assert_eq!(parse_sums(sums, "MinUI.zip").as_deref(), Some("cd34"));
        assert_eq!(
            parse_sums(sums, "baseos-rgsp-1.4.0.bosupd").as_deref(),
            Some("ab12")
        );
        assert_eq!(
            parse_sums(sums, "baseos-rgcubexx-1.5.4.bosupd").as_deref(),
            Some("ef56")
        );
        assert_eq!(
            parse_sums(sums, "baseos-rg35xxsp-1.5.4.bosupd").as_deref(),
            Some("789a")
        );
        assert_eq!(parse_sums(sums, "other"), None);
    }

    #[test]
    fn look_handles_prefixed_sums_and_digest_fallback() {
        struct Mock {
            listing: String,
            sums: Option<String>,
        }
        impl UpdateBackend for Mock {
            fn get(&mut self, url: &str) -> Result<String, String> {
                if url.ends_with(SUMS) {
                    self.sums.clone().ok_or_else(|| "no sums".into())
                } else {
                    Ok(self.listing.clone())
                }
            }
            fn fetch(
                &mut self,
                _: &str,
                _: &str,
                _: &Path,
                _: &mut dyn FnMut(u64),
            ) -> Result<(), String> {
                Ok(())
            }
        }

        let baseos = BaseOs {
            version: "1.4.0".into(),
            target: "rgcubexx".into(),
        };
        let sha = "723c3b85ec1ded868aab20eec647863ced0dd8c966a1091d748e4bfe6da0ce55";
        let bosupd = "baseos-rgcubexx-1.5.4.1.bosupd";

        // Subdirectory-prefixed SHA256SUMS (BaseOS v1.5.2+).
        let mut m = Mock {
            listing: SimUpdates::listing(BASEOS_REPO, "v1.5.4.1", bosupd),
            sums: Some(format!("{sha}  rgcubexx/{bosupd}\n")),
        };
        let found = look(&mut m, Part::BaseOs, Some(&baseos), None).unwrap();
        assert_eq!(found.version, "v1.5.4.1");
        assert_eq!(found.sha256, sha);

        // No SHA256SUMS asset at all, falling back to GitHub's asset digest.
        let mut m = Mock {
            listing: format!(
                r#"{{"tag_name":"v1.5.4.1","assets":[{{"name":"{bosupd}","size":62935040,"digest":"sha256:{sha}","browser_download_url":"https://github.com/cloudwithax/BaseOS/releases/download/v1.5.4.1/{bosupd}"}}]}}"#
            ),
            sums: None,
        };
        let found = look(&mut m, Part::BaseOs, Some(&baseos), None).unwrap();
        assert_eq!(found.sha256, sha);
    }

    #[test]
    fn confirming_keeps_the_new_system_and_drops_the_old() {
        let d = tempfile::tempdir().unwrap();
        let upd = d.path().join(UPDATE_DIR);
        std::fs::create_dir_all(upd.join("System.old")).unwrap();
        std::fs::write(upd.join("trial"), "1").unwrap();
        confirm(d.path());
        assert!(!upd.join("trial").exists());
        assert!(!upd.join("System.old").exists());
    }

    fn settle(u: &Updates, until: impl Fn(&UpdatesView) -> bool) -> UpdatesView {
        let start = Instant::now();
        loop {
            let v = u.view();
            if until(&v) || start.elapsed() > Duration::from_secs(10) {
                return v;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn only_unslots_own_baseos_is_offered() {
        struct Listing(&'static str);
        impl UpdateBackend for Listing {
            fn get(&mut self, url: &str) -> Result<String, String> {
                assert!(url.contains("/cloudwithax/BaseOS/"), "asked {url}");
                let file = format!("baseos-rg35xxsp-{}.bosupd", self.0.trim_start_matches('v'));
                Ok(match url.ends_with(SUMS) {
                    true => format!("ab12  {file}\n"),
                    false => SimUpdates::listing(BASEOS_REPO, self.0, &file),
                })
            }
            fn fetch(
                &mut self,
                _: &str,
                _: &str,
                _: &Path,
                _: &mut dyn FnMut(u64),
            ) -> Result<(), String> {
                unreachable!()
            }
        }
        let offered = |tag| {
            let on = SimUpdates::baseos();
            look(&mut Listing(tag), Part::BaseOs, Some(&on), None).is_ok()
        };
        assert!(offered("v1.7.2.1"));
        assert!(!offered("v1.7.2"));
        assert!(!offered("v1.8.0"));
        assert!(newer("v1.7.2.1", "1.7.2"), "upstream's 1.7.2 moves to ours");
    }

    #[test]
    fn an_upstream_baseos_waiting_at_the_root_is_set_aside() {
        let d = tempfile::tempdir().unwrap();
        let at = |name: &str| d.path().join(name);
        for name in [
            "baseos-rgcubexx-1.7.2.bosupd",
            "baseos-rgcubexx-1.8.0.bosupd.part",
            "renamed.bosupd",
            "baseos-rgcubexx-1.7.2.1.bosupd",
            "baseos-rgcubexx-1.7.2.2.bosupd.part",
            "notes.txt",
        ] {
            std::fs::write(at(name), name).unwrap();
        }
        std::fs::create_dir(at("baseos-rgcubexx-1.7.1.bosupd")).unwrap();
        let _u = Updates::spawn(Box::new(SimUpdates), d.path(), None);
        let mut left: Vec<String> = std::fs::read_dir(d.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        left.sort();
        assert_eq!(
            left,
            [
                "baseos-rgcubexx-1.7.1.bosupd",
                "baseos-rgcubexx-1.7.2.1.bosupd",
                "baseos-rgcubexx-1.7.2.2.bosupd.part",
                "baseos-rgcubexx-1.7.2.bosupd.bad",
                "notes.txt",
                "renamed.bosupd.bad",
            ]
        );
    }

    #[test]
    fn an_older_unslot_finds_the_release_and_downloads_its_pack_to_the_root() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("System")).unwrap();
        std::fs::write(d.path().join(VERSION_FILE), "v2.0.0\n").unwrap();
        let u = Updates::spawn(Box::new(SimUpdates), d.path(), Some(SimUpdates::baseos()));
        u.check();
        let v = settle(&u, |v| {
            v.unslot.stage == Stage::Available(SimUpdates::UNSLOT.into())
        });
        assert_eq!(v.unslot.current.as_deref(), Some("v2.0.0"));
        let v = settle(&u, |v| {
            v.baseos
                .as_ref()
                .is_some_and(|b| b.stage != Stage::Checking)
        });
        assert_eq!(
            v.baseos.unwrap().stage,
            Stage::Available(SimUpdates::BASEOS.into())
        );
        u.download(Part::Unslot);
        settle(&u, |v| matches!(v.unslot.stage, Stage::Ready(_)));
        assert!(
            d.path()
                .join(crate::pak::file_name(SimUpdates::UNSLOT))
                .exists(),
            "the pack is not on the card"
        );
        u.download(Part::BaseOs);
        settle(&u, |v| {
            v.baseos
                .as_ref()
                .is_some_and(|b| matches!(b.stage, Stage::Ready(_)))
        });
        assert!(d.path().join("baseos-rg35xxsp-1.5.0.1.bosupd").exists());
    }

    /// The pretend releases, coming in as the test says: each count of bytes is reported, then
    /// the test is told and the next waits for its go.
    struct Stepped {
        bytes: Vec<u64>,
        told: Sender<()>,
        go: Receiver<()>,
    }

    impl UpdateBackend for Stepped {
        fn get(&mut self, url: &str) -> Result<String, String> {
            SimUpdates.get(url)
        }

        fn fetch(
            &mut self,
            url: &str,
            sha256: &str,
            dest: &Path,
            progress: &mut dyn FnMut(u64),
        ) -> Result<(), String> {
            for &n in &self.bytes {
                progress(n);
                let _ = self.told.send(());
                let _ = self.go.recv();
            }
            SimUpdates.fetch(url, sha256, dest, &mut |_| {})
        }

        fn release_key(&self) -> [u8; 32] {
            SimUpdates.release_key()
        }
    }

    #[test]
    fn a_download_only_counts_up_then_is_verified_before_it_is_ready() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("System")).unwrap();
        std::fs::write(d.path().join(VERSION_FILE), "v2.0.0\n").unwrap();
        let (told, heard) = channel();
        let (go, wait) = channel();
        // A quarter, three quarters, the `.part` gone as it is moved into place, a retry
        // starting over, then the whole 4096 of it.
        let bytes = vec![1024, 3072, 0, 2048, 4096];
        let backend = Stepped {
            bytes: bytes.clone(),
            told,
            go: wait,
        };
        let u = Updates::spawn(Box::new(backend), d.path(), None);
        u.check();
        settle(&u, |v| matches!(v.unslot.stage, Stage::Available(_)));
        u.download(Part::Unslot);
        let v = SimUpdates::UNSLOT.to_string();
        let mut seen = Vec::new();
        for _ in &bytes {
            heard.recv().unwrap();
            seen.push(u.view().unslot.stage);
            go.send(()).unwrap();
        }
        assert_eq!(
            seen,
            [
                Stage::Downloading(v.clone(), 25),
                Stage::Downloading(v.clone(), 75),
                Stage::Downloading(v.clone(), 75),
                Stage::Downloading(v.clone(), 75),
                Stage::Verifying(v.clone()),
            ]
        );
        let done = settle(&u, |v| matches!(v.unslot.stage, Stage::Ready(_)));
        assert_eq!(done.unslot.stage, Stage::Ready(v));
        assert!(seen.iter().all(Stage::fetching) && !done.unslot.stage.fetching());
    }

    /// The pretend releases, held to unslot's own key, which did not sign them.
    struct Unsigned(SimUpdates);

    impl UpdateBackend for Unsigned {
        fn get(&mut self, url: &str) -> Result<String, String> {
            self.0.get(url)
        }

        fn fetch(
            &mut self,
            url: &str,
            sha256: &str,
            dest: &Path,
            progress: &mut dyn FnMut(u64),
        ) -> Result<(), String> {
            self.0.fetch(url, sha256, dest, progress)
        }
    }

    #[test]
    fn a_pack_unslot_did_not_sign_is_not_kept() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("System")).unwrap();
        std::fs::write(
            d.path().join(VERSION_FILE),
            "v2.0.0
",
        )
        .unwrap();
        let u = Updates::spawn(Box::new(Unsigned(SimUpdates)), d.path(), None);
        u.check();
        settle(&u, |v| matches!(v.unslot.stage, Stage::Available(_)));
        u.download(Part::Unslot);
        let v = settle(&u, |v| v.error.is_some());
        assert!(
            matches!(v.unslot.stage, Stage::Available(_)),
            "{:?}",
            v.unslot.stage
        );
        assert!(
            v.error
                .as_deref()
                .is_some_and(|e| e.contains("not signed by unslot")),
            "{:?}",
            v.error
        );
        assert!(!d
            .path()
            .join(crate::pak::file_name(SimUpdates::UNSLOT))
            .exists());
    }

    #[test]
    fn the_latest_unslot_is_up_to_date() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(d.path().join("System")).unwrap();
        std::fs::write(d.path().join(VERSION_FILE), SimUpdates::UNSLOT).unwrap();
        let u = Updates::spawn(Box::new(SimUpdates), d.path(), None);
        u.check();
        let v = settle(&u, |v| {
            v.unslot.stage != Stage::Checking && v.unslot.stage != Stage::Unchecked
        });
        assert_eq!(v.unslot.stage, Stage::UpToDate);
        assert_eq!(v.baseos, None, "a BaseOS row with no BaseOS");
    }

    /// A pack no key of unslot's signed, at the card's root.
    fn stray(root: &Path, version: &str) -> PathBuf {
        let path = root.join(crate::pak::file_name(version));
        let bytes = crate::pak::build::pack(version, b"the update", [9; 32], |_| {});
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn only_the_pack_fetched_from_the_custom_server_goes_in_unsigned() {
        let d = tempfile::tempdir().unwrap();
        let (root, key) = (d.path(), crate::pak::build::test_key());
        let server = Server::parse("dev/unslot").unwrap();
        set_server(root, Some(&server)).unwrap();
        let out = root.join("out.zip");
        let first = stray(root, "v3.0.0");
        assert!(unpack(&first, &out, &key).is_err(), "a stray pack went in");
        let second = stray(root, "v2.0.0");
        assert!(keep(root, &second, &key, false).is_err());
        keep(root, &second, &key, true).unwrap();
        assert!(!first.exists(), "the launcher would pick the other pack");
        assert_eq!(unpack(&second, &out, &key).unwrap(), "v2.0.0");
        assert!(root.join(UPDATE_DIR).join(FROM_FILE).exists());

        // Going back to official leaves neither the pack nor the say-so for it.
        set_server(root, None).unwrap();
        assert!(!second.exists());
        let again = stray(root, "v2.0.0");
        assert!(unpack(&again, &out, &key).is_err());
        assert_eq!(self::server(root), None);
    }

    #[test]
    fn a_custom_server_without_this_devices_pack_or_its_checksum_is_denied() {
        struct Fixed(String);
        impl UpdateBackend for Fixed {
            fn get(&mut self, url: &str) -> Result<String, String> {
                // Not Gitea, so GitLab's address is asked next.
                match url.contains("/api/v1/") {
                    true => Err("404".into()),
                    false => Ok(self.0.clone()),
                }
            }
            fn fetch(
                &mut self,
                _: &str,
                _: &str,
                _: &Path,
                _: &mut dyn FnMut(u64),
            ) -> Result<(), String> {
                unreachable!()
            }
        }
        let server = Server::parse("https://gitlab.com/dev/unslot").unwrap();
        let try_with = |files: &str| {
            let listing = format!(r#"[{{"tag_name":"v3.0.0","assets":{{"links":[{files}]}}}}]"#);
            look(&mut Fixed(listing), Part::Unslot, None, Some(&server)).map(|f| f.version)
        };
        assert!(try_with("").is_err());
        let pack = format!(
            r#"{{"name":"{}","url":"https://gitlab.com/a"}}"#,
            crate::pak::file_name("v3.0.0")
        );
        assert!(try_with(&pack).is_err(), "no checksum, but it was taken");
        assert!(try_with(r#"{"name":"other.zip","url":"https://gitlab.com/a"}"#).is_err());
    }
}
