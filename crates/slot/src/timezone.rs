//! The time zone, kept by BaseOS and read through its `timedatectl`.
//!
//! `timedatectl set-timezone <Zone>` checks the zone against the zoneinfo folder, remembers it
//! across restarts and points /etc/localtime at it. slot only asks it to, and lists the zones from
//! the folder itself. BaseOS before 1.5 has no `timedatectl`, and then there is nothing to pick.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

const TIMEDATECTL: &str = "/usr/bin/timedatectl";
const ZONEINFO: &str = "/usr/share/zoneinfo";
/// Where a desktop or a test points slot at its own `timedatectl` and zoneinfo folder.
pub const TIMEDATECTL_ENV: &str = "UNSLOT_TIMEDATECTL";
pub const ZONEINFO_ENV: &str = "UNSLOT_ZONEINFO";

/// The folders of zoneinfo that are a part of the world. The rest of what it holds is old names
/// for zones these have (`US/`, `Brazil/`, `GB`), the `Etc/` fixed offsets, and the `posix/` and
/// `right/` copies, none of which a person looks for. A list, not a walk, so those stay out.
const REGIONS: [&str; 10] = [
    "Africa",
    "America",
    "Antarctica",
    "Arctic",
    "Asia",
    "Atlantic",
    "Australia",
    "Europe",
    "Indian",
    "Pacific",
];

/// What the zone for UTC is called, on the page and to `timedatectl`.
pub const UTC: &str = "Etc/UTC";

/// Whether the clocks shown are in the time zone. Set once a `TimeZone` is in use, so a thread
/// with no app to ask (a screenshot being named) agrees with it.
static LOCAL: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug)]
pub struct TimeZone {
    timedatectl: PathBuf,
    zoneinfo: PathBuf,
}

impl TimeZone {
    pub fn new(timedatectl: impl Into<PathBuf>, zoneinfo: impl Into<PathBuf>) -> TimeZone {
        TimeZone {
            timedatectl: timedatectl.into(),
            zoneinfo: zoneinfo.into(),
        }
    }

    /// The time zone of this device, if it can be set: on BaseOS with a `timedatectl`, or where
    /// the environment names one. Anywhere else the clock stays as the player set it.
    pub fn detect() -> Option<TimeZone> {
        let named = std::env::var_os(TIMEDATECTL_ENV).map(PathBuf::from);
        if named.is_none() && crate::baseos::var("BASEOS_VERSION").is_none() {
            return None;
        }
        let zone = TimeZone::new(
            named.unwrap_or_else(|| TIMEDATECTL.into()),
            std::env::var_os(ZONEINFO_ENV).unwrap_or_else(|| ZONEINFO.into()),
        );
        zone.timedatectl.is_file().then_some(zone)
    }

    /// Starts clocks off in the zone's time, and has the C library read what /etc/localtime says.
    pub fn enable(&self) {
        LOCAL.store(true, Ordering::Relaxed);
        reload();
    }

    /// The zone now in force, `Europe/Paris`, or None if `timedatectl` would not say.
    pub fn current(&self) -> Option<String> {
        let out = Command::new(&self.timedatectl)
            .args(["show", "-p", "Timezone", "--value"])
            .stdin(Stdio::null())
            .stderr(Stdio::null())
            .output()
            .ok()?;
        let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !name.is_empty()).then_some(name)
    }

    /// Puts the device in `zone`, which has to be one of the zoneinfo folder's.
    pub fn set(&self, zone: &str) -> Result<(), String> {
        if !self.is_zone(zone) {
            return Err(format!("{zone} is not a time zone"));
        }
        let out = Command::new(&self.timedatectl)
            .args(["set-timezone", zone])
            .stdin(Stdio::null())
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            let said = String::from_utf8_lossy(&out.stderr);
            return Err(said.lines().last().unwrap_or("failed").trim().to_string());
        }
        reload();
        Ok(())
    }

    /// The regions with zones to pick from, and UTC after them.
    pub fn regions(&self) -> Vec<String> {
        let mut regions: Vec<String> = REGIONS
            .iter()
            .filter(|r| !self.zones(r).is_empty())
            .map(|r| r.to_string())
            .collect();
        if self.is_zone(UTC) {
            regions.push("UTC".into());
        }
        regions
    }

    /// Every zone in `region`, named from the folder (`America/Indiana/Indianapolis`) and sorted.
    pub fn zones(&self, region: &str) -> Vec<String> {
        let mut zones = Vec::new();
        if REGIONS.contains(&region) {
            self.walk(region, &mut zones);
        }
        zones.sort();
        zones
    }

    fn walk(&self, dir: &str, zones: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(self.zoneinfo.join(dir)) else {
            return;
        };
        for entry in entries.flatten() {
            let Some(name) = entry.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let at = format!("{dir}/{name}");
            let path = entry.path();
            if name.starts_with('.') {
                continue;
            }
            if path.is_dir() {
                self.walk(&at, zones);
            } else if is_tzif(&path) {
                zones.push(at);
            }
        }
    }

    /// Whether `zone` is a file of the zoneinfo folder that holds a time zone, and cannot reach
    /// out of it.
    fn is_zone(&self, zone: &str) -> bool {
        let clean = !zone.is_empty()
            && !zone.starts_with('/')
            && zone
                .split('/')
                .all(|p| !p.is_empty() && p != "." && p != "..");
        clean && is_tzif(&self.zoneinfo.join(zone))
    }

    /// Seconds the zone is ahead of UTC at `utc`.
    pub fn offset_secs(&self, utc: i64) -> i64 {
        offset_secs(utc)
    }
}

/// `secs` as the wall clock reads in the time zone, if the device has one; as it is if not.
pub fn local(secs: i64) -> i64 {
    match LOCAL.load(Ordering::Relaxed) {
        true => secs + offset_secs(secs),
        false => secs,
    }
}

/// Zone files start with `TZif`: that keeps out `tzdata.zi`, the `.tab` files and the like.
fn is_tzif(path: &Path) -> bool {
    use std::io::Read;
    let mut magic = [0u8; 4];
    std::fs::File::open(path)
        .and_then(|mut f| f.read_exact(&mut magic))
        .is_ok()
        && &magic == b"TZif"
}

/// A zone as a person says it: "New York", "Argentina / Buenos Aires".
pub fn label(zone: &str) -> String {
    let zone = zone.strip_prefix("Etc/").unwrap_or(zone);
    let parts: Vec<&str> = zone.split('/').collect();
    let (_, place) = match parts.split_first() {
        Some((region, rest)) if !rest.is_empty() => (*region, rest),
        _ => return zone.replace('_', " "),
    };
    place.join(" / ").replace('_', " ")
}

#[cfg(unix)]
fn reload() {
    extern "C" {
        fn tzset();
    }
    // SAFETY: tzset takes no arguments and only reads the environment and /etc/localtime.
    unsafe { tzset() }
}

#[cfg(not(unix))]
fn reload() {}

#[cfg(unix)]
fn offset_secs(utc: i64) -> i64 {
    let t = utc as libc::time_t;
    // SAFETY: `tm` is a zeroed plain struct that localtime_r fills in, from a valid time_t.
    unsafe {
        let mut tm: libc::tm = std::mem::zeroed();
        match libc::localtime_r(&t, &mut tm).is_null() {
            true => 0,
            false => tm.tm_gmtoff as i64,
        }
    }
}

#[cfg(not(unix))]
fn offset_secs(_: i64) -> i64 {
    0
}
