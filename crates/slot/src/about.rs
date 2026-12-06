//! What the About screen tells whoever is helping with a bug report: the release, the handheld,
//! the OS under slot, and the readings that change while it is open.

use std::path::Path;

use slot_input::Millis;
use slot_ui::{AboutInfo, Storage};

use crate::app::App;
use crate::build_info::Build;
use crate::{baseos, disk, pak, update};

/// How often the readings are taken again while About is open: the battery, the address and
/// the room on the card can all change under it.
pub const POLL_MS: Millis = 2_000;

const OSRELEASE: &str = "/proc/sys/kernel/osrelease";
/// Where TrimUI's firmware keeps its version, as `System/a133p/launch.sh` logs it.
const TRIMUI_VERSION: &str = "/etc/version";

pub fn info(app: &App) -> AboutInfo {
    let firmware = match pak::CHIP {
        "a133p" => first_line(TRIMUI_VERSION),
        _ => None,
    };
    let (pw, ph) = app.panel();
    let display = (pw > 0 && ph > 0).then(|| format!("{pw}x{ph}"));
    AboutInfo {
        version: version(app.root()),
        device: device(
            baseos::var("BASEOS_MODEL"),
            baseos::var("BASEOS_TARGET"),
            pak::CHIP,
        ),
        os: os(
            pak::CHIP,
            baseos::var("BASEOS_VERSION"),
            firmware,
            first_line(OSRELEASE),
        ),
        hostname: app.hostname_label().to_string(),
        ip: app.wifi_view().ip.clone(),
        battery: app.battery(),
        storage: app.root().and_then(disk::space).map(|s| Storage {
            used: s.used,
            total: s.total,
        }),
        display,
        ram: ram_label(),
        uptime: uptime_label(),
    }
}

fn ram_label() -> Option<String> {
    let text = std::fs::read_to_string("/proc/meminfo").ok()?;
    let kb = text.lines().find_map(|l| {
        let rest = l.strip_prefix("MemTotal:")?.trim();
        rest.split_whitespace().next()?.parse::<u64>().ok()
    })?;
    Some(format!("{} RAM", slot_ui::size_label(kb * 1024)))
}

fn uptime_label() -> Option<String> {
    let text = std::fs::read_to_string("/proc/uptime").ok()?;
    let secs: u64 = slot_power::uptime_seconds(&text)?.parse().ok()?;
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;
    Some(if days > 0 {
        format!("UP {days}d {}h", hours % 24)
    } else if hours > 0 {
        format!("UP {hours}h {}m", mins % 60)
    } else {
        format!("UP {}m", mins.max(1))
    })
}

/// The release that put System on the card, else the version this build was made as.
pub fn version(root: Option<&Path>) -> String {
    root.and_then(update::installed_version)
        .unwrap_or_else(|| format!("v{}", Build::current().version))
}

/// The handheld by the name BaseOS gives it, or a readable one for its target, and the chip.
pub fn device(model: Option<String>, target: Option<String>, chip: &str) -> String {
    let name = model.filter(|m| !m.trim().is_empty()).or_else(|| {
        target
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(target_name)
    });
    let chip = chip.to_uppercase();
    match name {
        Some(name) => format!("{} \u{b7} {chip}", name.trim()),
        None => chip,
    }
}

/// The names Anbernic and TrimUI sell BaseOS's targets as.
fn target_name(target: &str) -> String {
    let name = match target {
        "rgcubexx" => "Anbernic RG CubeXX",
        "rg28xx" => "Anbernic RG28XX",
        "rg34xx" => "Anbernic RG34XX",
        // BaseOS names the RG 34XX SP "rgsp" too.
        "rg34xxsp" | "rgsp" => "Anbernic RG34XX SP",
        "rg35xx2024" => "Anbernic RG35XX 2024",
        "rg35xxh" => "Anbernic RG35XX H",
        "rg35xxplus" => "Anbernic RG35XX Plus",
        "rg35xxpro" => "Anbernic RG35XX Pro",
        "rg35xxsp" => "Anbernic RG35XX SP",
        "rg40xxh" => "Anbernic RG40XX H",
        "rg40xxv" => "Anbernic RG40XX V",
        "brick" => "TrimUI Brick",
        "brickpro" => "TrimUI Brick Pro",
        "smartpro" => "TrimUI Smart Pro",
        other => return other.to_uppercase(),
    };
    name.into()
}

/// The OS under slot: BaseOS on the H700s, TrimUI's own firmware on the A133Ps, and the
/// kernel's release.
pub fn os(
    chip: &str,
    baseos: Option<String>,
    firmware: Option<String>,
    kernel: Option<String>,
) -> String {
    let system = match (baseos, chip) {
        (Some(v), _) => Some(format!("BaseOS {v}")),
        (None, "a133p") => {
            Some(firmware.map_or_else(|| "TrimUI stock".to_string(), |v| format!("TrimUI {v}")))
        }
        (None, _) => None,
    };
    let parts: Vec<String> = system
        .into_iter()
        .chain(kernel.map(|k| format!("Linux {k}")))
        .collect();
    match parts.is_empty() {
        true => "Unknown".into(),
        false => parts.join(" \u{b7} "),
    }
}

fn first_line(path: &str) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()?
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .map(str::to_string)
}
