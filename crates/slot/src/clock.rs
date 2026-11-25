//! The card's own memory of the time.
//!
//! A handheld that has sat with its battery flat comes up with a clock that never kept going:
//! 1970, or the date its firmware was built. slot writes the time down as it runs, so a boot like
//! that can be put back to the last minute slot was sure of rather than asking the player for the
//! date again. The put-back time is behind by exactly as long as the handheld lay dead, so it is
//! marked uncertain and corrected once from the network, the first time the Wi-Fi is up.

use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{channel, Receiver, TryRecvError};

use slot_power::Power;
use slot_store::{atomic_write, days_from_civil};
use slot_ui::Millis;

/// Where the last time slot was sure of is kept: small enough to write often.
pub const CLOCK_FILE: &str = "Config/clock";

/// Anything before this is a clock that never got set: 2020-01-01T00:00:00Z.
pub const CLOCK_FLOOR: i64 = 1_577_836_800;

/// How far behind the last known time a clock may be and still be believed. A restart is seconds;
/// this covers the file being written a moment before the clock it recorded was read.
const BEHIND_SLACK: i64 = 120;

/// How often the time is written down while slot runs.
const SAVE_EVERY: Millis = 10 * 60 * 1000;

/// How long to leave the network alone after a try that came back with nothing.
const RETRY: Millis = 5 * 60 * 1000;

/// How long a try may be out before it is given up on and tried again later.
const ASK_TIMEOUT: Millis = 30 * 1000;

/// Where the time comes from: plain HTTP so a clock that lay dead across a TLS certificate
/// rotation does not reject the server's certificate before it can correct itself. Tried in order
/// in case one host is blocked or unreachable.
const TIME_URLS: &[&str] = &[
    "http://connectivitycheck.gstatic.com/generate_204",
    "http://captive.apple.com/hotspot-detect.html",
];
/// A name of our own for the HTTP request.
const USER_AGENT: &str = "unslot";

const DAY: i64 = 86_400;

/// The last time slot was sure of, and whether it is only an approximation.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub struct Mark {
    pub utc: i64,
    /// Set when the time was put back from this file at boot, and so is behind by however long
    /// the handheld lay dead, until the network says otherwise.
    pub uncertain: bool,
}

fn path(root: &Path) -> PathBuf {
    root.join(CLOCK_FILE)
}

/// The card's memory, if it has one to put the clock back from. A file that makes no sense is as
/// good as none: the picker is still there for that.
pub fn read(root: &Path) -> Option<Mark> {
    let text = std::fs::read_to_string(path(root)).ok()?;
    let get = |key: &str| {
        text.lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .find_map(|l| l.split_once('=').filter(|(k, _)| k.trim() == key))
            .map(|(_, v)| v.trim())
    };
    let utc: i64 = get("utc")?.parse().ok()?;
    if utc < CLOCK_FLOOR {
        return None;
    }
    Some(Mark {
        utc,
        uncertain: get("uncertain") == Some("1"),
    })
}

/// Writes the time down atomically, so a card pulled out mid-write still has the one before.
pub fn write(root: &Path, mark: Mark) -> io::Result<()> {
    std::fs::create_dir_all(root.join("Config"))?;
    let text = format!("utc={}\nuncertain={}\n", mark.utc, mark.uncertain as u8);
    atomic_write(&path(root), text.as_bytes())
}

/// Whether the clock the kernel came up with is one to put back from the card: never set at all,
/// or behind the last time slot was sure of, which a firmware's build date always is.
pub fn wiped(secs: i64, known: i64) -> bool {
    secs < CLOCK_FLOOR || secs.saturating_add(BEHIND_SLACK) < known
}

/// Whether the time now is one worth writing down: not a clock that never got set, and not one
/// that has fallen behind what the card already knows.
pub fn believable(secs: i64, mark: Option<Mark>) -> bool {
    secs >= CLOCK_FLOOR && mark.is_none_or(|m| secs.saturating_add(BEHIND_SLACK) >= m.utc)
}

/// Where a correction comes from, off the UI thread so a slow network never holds a frame up.
pub trait NetTime: Send {
    fn ask(&mut self) -> Receiver<Option<i64>>;
}

/// The network's own clock, from the `Date` of an HTTP reply through the curl the card already
/// ships for its updates.
pub struct Curl;

impl NetTime for Curl {
    fn ask(&mut self) -> Receiver<Option<i64>> {
        let (tx, rx) = channel();
        let spawned = std::thread::Builder::new()
            .name("slot-clock".into())
            .spawn(move || {
                let _ = tx.send(date_over_http());
            });
        if let Err(e) = spawned {
            eprintln!("slot: clock: {e}");
        }
        rx
    }
}

/// The card's memory as it is kept up to date while slot runs.
pub struct Keep {
    mark: Option<Mark>,
    /// When the time was last written down, in slot's own milliseconds.
    saved_at: Option<Millis>,
    source: Box<dyn NetTime>,
    /// The try at the network that is out, and when it was sent.
    job: Option<(Receiver<Option<i64>>, Millis)>,
    /// When the network may be tried again.
    retry_at: Millis,
}

impl Keep {
    /// The memory the card holds, as a boot reads it.
    pub fn load(root: &Path) -> Keep {
        Keep {
            mark: read(root),
            ..Keep::unknown()
        }
    }

    /// Nothing known yet, as before a boot has read the card.
    pub fn unknown() -> Keep {
        Keep {
            mark: None,
            saved_at: None,
            source: Box::new(Curl),
            job: None,
            retry_at: 0,
        }
    }

    pub fn mark(&self) -> Option<Mark> {
        self.mark
    }

    /// Whether the time now is one slot put back rather than one it saw run.
    pub fn uncertain(&self) -> bool {
        self.mark.is_some_and(|m| m.uncertain)
    }

    /// Where a correction comes from. Tests hand this a time rather than reach the network.
    pub fn set_net_time(&mut self, source: Box<dyn NetTime>) {
        self.source = source;
    }

    /// Notes the time as one slot knows it: the picker's answer, or the network's.
    pub fn sure(&mut self, root: &Path, secs: i64) {
        if secs < CLOCK_FLOOR {
            return;
        }
        self.remember(
            root,
            Mark {
                utc: secs,
                uncertain: false,
            },
        );
        self.retry_at = 0;
    }

    /// Puts the clock back when the kernel came up without one, and says what it was set to.
    pub fn restore(&mut self, root: &Path, power: &mut Power) -> Option<i64> {
        let mark = self.mark?;
        if !wiped(power.now(), mark.utc) {
            return None;
        }
        power.set_clock(mark.utc);
        self.remember(
            root,
            Mark {
                utc: mark.utc,
                uncertain: true,
            },
        );
        // The correction may go out as soon as there is internet for it.
        self.retry_at = 0;
        Some(mark.utc)
    }

    /// Writes the time down now, as at sleep and before slot goes. Only a time worth believing is
    /// written, so a clock that is still wrong never takes the place of one that was right.
    pub fn save(&mut self, root: &Path, secs: i64, now: Millis) {
        self.saved_at = Some(now);
        if !believable(secs, self.mark) {
            return;
        }
        self.remember(
            root,
            Mark {
                utc: secs,
                uncertain: self.uncertain(),
            },
        );
    }

    /// Keeps the memory current, and takes a correction from the network when the clock is only
    /// an approximation and there is internet to take one from.
    pub fn tick(&mut self, root: &Path, power: &mut Power, now: Millis, online: bool) {
        let secs = power.now();
        if self
            .saved_at
            .is_none_or(|at| now.saturating_sub(at) >= SAVE_EVERY)
        {
            self.save(root, secs, now);
        }
        self.poll(root, power, now, online);
    }

    fn poll(&mut self, root: &Path, power: &mut Power, now: Millis, online: bool) {
        if let Some((job, asked)) = self.job.take() {
            match job.try_recv() {
                Ok(got) => self.take(root, power, got, now),
                Err(TryRecvError::Empty) if now.saturating_sub(asked) < ASK_TIMEOUT => {
                    self.job = Some((job, asked));
                }
                Err(_) => self.retry_at = now.saturating_add(RETRY),
            }
            return;
        }
        if !online || !self.uncertain() || now < self.retry_at {
            return;
        }
        self.job = Some((self.source.ask(), now));
    }

    fn take(&mut self, root: &Path, power: &mut Power, got: Option<i64>, now: Millis) {
        // A clock the player set while the try was out is the one to keep.
        match got {
            Some(secs) if secs >= CLOCK_FLOOR && self.uncertain() => {
                power.set_clock(secs);
                eprintln!("slot: clock: {secs} from the network");
                self.sure(root, secs);
            }
            _ => self.retry_at = now.saturating_add(RETRY),
        }
    }

    fn remember(&mut self, root: &Path, mark: Mark) {
        self.mark = Some(mark);
        if let Err(e) = write(root, mark) {
            eprintln!("slot: clock: {}: {e}", path(root).display());
        }
    }
}

/// The time of an HTTP reply's `Date`, through the card's curl. Only the headers are asked for,
/// and any status will do: every reply carries them, and only a network that cannot be reached
/// gives none.
fn date_over_http() -> Option<i64> {
    TIME_URLS.iter().find_map(|url| date_from_url(url))
}

fn date_from_url(url: &str) -> Option<i64> {
    let out = Command::new("curl")
        .args([
            "-sS",
            "-I",
            "--connect-timeout",
            "5",
            "--max-time",
            "10",
            "-A",
            USER_AGENT,
        ])
        .arg(url)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    date_from_headers(&String::from_utf8_lossy(&out.stdout))
}

/// The UTC second of the reply's last `Date` header.
pub fn date_from_headers(reply: &str) -> Option<i64> {
    let value = reply.lines().rev().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.trim()
            .eq_ignore_ascii_case("date")
            .then_some(value.trim())
    })?;
    http_date(value)
}

/// `Wed, 12 Aug 2026 18:23:42 GMT`, the one of the three forms servers still send.
fn http_date(text: &str) -> Option<i64> {
    let mut parts = text.split_whitespace();
    parts.next()?; // "Wed,"
    let day: i64 = parts.next()?.parse().ok()?;
    let month = match parts.next()? {
        "Jan" => 1,
        "Feb" => 2,
        "Mar" => 3,
        "Apr" => 4,
        "May" => 5,
        "Jun" => 6,
        "Jul" => 7,
        "Aug" => 8,
        "Sep" => 9,
        "Oct" => 10,
        "Nov" => 11,
        "Dec" => 12,
        _ => return None,
    };
    let year: i64 = parts.next()?.parse().ok()?;
    let mut hms = parts.next()?.split(':');
    let hh: i64 = hms.next()?.parse().ok()?;
    let mm: i64 = hms.next()?.parse().ok()?;
    let ss: i64 = hms.next()?.parse().ok()?;
    if !(2020..=2100).contains(&year)
        || !(1..=31).contains(&day)
        || !(0..24).contains(&hh)
        || !(0..60).contains(&mm)
    {
        return None;
    }
    if !(0..61).contains(&ss) {
        return None;
    }
    Some(days_from_civil(year, month, day) * DAY + hh * 3600 + mm * 60 + ss)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_urls_use_plain_http_so_an_old_clock_never_deadlocks_tls() {
        assert!(TIME_URLS.len() >= 2);
        for url in TIME_URLS {
            assert!(
                url.starts_with("http://"),
                "clock recovery URL must not require TLS: {url}"
            );
        }
    }
}
