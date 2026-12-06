#[cfg(unix)]
use std::ffi::{c_int, c_ulong, c_void};
use std::fs;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::{Battery, Charge, LedState, Platform};

const TOP_STEP: u32 = 9;

/// What the dimmest step lights: low enough to play at night, high enough that no panel calls it
/// dark. The steps below it are the picture's own dim, which goes on down to a quarter.
const BACKLIGHT_FLOOR: f64 = 0.35;

const BACKLIGHT_CURVE: f64 = 1.0;

const DEV_INPUT: &str = "/dev/input";

const DEV: &str = "/dev";

/// Bluetooth, then Microsoft, as a hidraw node's uevent gives them.
const XBOX_BT: &str = "HID_ID=0005:0000045E:";

const RUN_DIR: &str = "/run";

const CARD_LOG: &str = "/data/slot-card.log";

const WIFI_MODULE: &str = "8821cs";
/// How long a power off waits for the Wi-Fi driver to unload before going on without it.
const WIFI_UNLOAD_WAIT: Duration = Duration::from_secs(5);

const KERNEL_LINES: usize = 40;

pub fn uptime_seconds(s: &str) -> Option<String> {
    let first = s.split_whitespace().next()?;
    if !first.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    if !first.chars().any(|c| c.is_ascii_digit()) {
        return None;
    }
    Some(first.to_string())
}

pub fn record_first_frame(run: &Path, uptime: &str) {
    let marker = run.join("boot-first-frame");
    let again = marker.exists();
    if !again {
        let _ = fs::write(&marker, format!("{uptime}\n"));
    }
    let label = if again {
        "first-frame-again"
    } else {
        "first-frame"
    };
    if let Ok(mut f) = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(run.join("boot-trace"))
    {
        let _ = writeln!(f, "{uptime} {label}");
    }
}

pub fn trace_first_frame() {
    if let Ok(raw) = fs::read_to_string("/proc/uptime") {
        if let Some(up) = uptime_seconds(&raw) {
            record_first_frame(Path::new(RUN_DIR), &up);
        }
    }
}

const EV_FF: u16 = 0x15;
const FF_RUMBLE: u16 = 0x50;
#[cfg(unix)]
const EVIOCSFF: c_ulong = 0x4030_4580;

const DISPDBG_MAX: u32 = 255;

/// sunxi disp2's ioctl that sets lcd0's backlight, 0 to 255, as TrimUI's own settings do.
#[cfg(unix)]
const DISP_LCD_SET_BRIGHTNESS: c_ulong = 0x102;

/// TrimUI's A133P handhelds' rumble motor: GPIO PH3, which System/a133p/launch.sh exports, turns
/// it on and off, and the motor class sets how hard it drives it, in microvolts.
const MOTOR_GPIO: &str = "class/gpio/gpio227/value";
const MOTOR_VOLTAGE: &str = "class/motor/voltage";
const MOTOR_MIN_UV: u64 = 500_000;
/// The Brick Pro's driver takes 3.3 V, but NextUI found it harsh past 2.5 V, so none goes past it.
const MOTOR_MAX_UV: u64 = 2_500_000;

enum Backlight {
    Class(PathBuf),
    Dispdbg(PathBuf),
    /// sunxi disp2's device, where neither of the others is there.
    Disp(PathBuf),
}

enum Led {
    Multi(PathBuf),
    Mono { dir: PathBuf, max: u32 },
}

pub struct DevicePlatform {
    root: PathBuf,
    sysfs: PathBuf,
    sound_cards: PathBuf,
    backlight: Option<Backlight>,
    max_brightness: u32,
    battery: Option<PathBuf>,
    rtc: Option<PathBuf>,
    motor: Option<Motor>,
    gpio_motor: Option<GpioMotor>,
    pad_motor: PadMotor,
    ff_pads: FfPadMotors,
    led: Option<Led>,
}

impl DevicePlatform {
    pub fn new(root: PathBuf) -> Self {
        DevicePlatform::probe(Path::new("/sys"), root)
    }

    pub fn with_sound_cards(mut self, cards: PathBuf) -> Self {
        self.sound_cards = cards;
        self
    }

    pub fn probe(sysfs: &Path, root: PathBuf) -> Self {
        let class = first_dir(&sysfs.join("class/backlight"), |d| {
            d.join("brightness").is_file()
        });
        let max_brightness = class
            .as_ref()
            .and_then(|d| read_number(&d.join("max_brightness")))
            .unwrap_or(DISPDBG_MAX);
        let backlight = match class {
            Some(dir) => Some(Backlight::Class(dir)),
            None => {
                let dbg = sysfs.join("kernel/debug/dispdbg");
                if dbg.join("param").is_file() {
                    Some(Backlight::Dispdbg(dbg))
                } else if sysfs.join("class/disp/disp").is_dir() {
                    Some(Backlight::Disp(Path::new(DEV).join("disp")))
                } else {
                    None
                }
            }
        };
        let battery = first_dir(&sysfs.join("class/power_supply"), is_battery);
        let rtc = first_dir(&sysfs.join("class/rtc"), |_| true);
        let motor = Motor::open(sysfs);
        let gpio_motor = match motor {
            Some(_) => None,
            None => GpioMotor::find(sysfs),
        };
        let led = first_dir(&sysfs.join("class/leds"), |d| {
            d.join("multi_intensity").is_file() || d.join("brightness").is_file()
        })
        .map(|dir| {
            if dir.join("multi_intensity").is_file() {
                Led::Multi(dir)
            } else {
                let max = read_number(&dir.join("max_brightness")).unwrap_or(255);
                Led::Mono { dir, max }
            }
        });
        let internal_motor = motor.as_ref().map(|m| m.name.clone());
        DevicePlatform {
            root,
            sysfs: sysfs.to_path_buf(),
            sound_cards: PathBuf::from(SOUND_CARDS),
            backlight,
            max_brightness,
            battery,
            rtc,
            motor,
            gpio_motor,
            pad_motor: PadMotor {
                sysfs: sysfs.to_path_buf(),
                node: None,
                level: 0,
            },
            ff_pads: FfPadMotors {
                sysfs: sysfs.to_path_buf(),
                internal: internal_motor,
                pads: Vec::new(),
                strength: 0,
            },
            led,
        }
    }

    fn breadcrumb(&self, line: &str) {
        use std::io::Write;
        let dir = self.root.join("Logs");
        let _ = fs::create_dir_all(&dir);
        if let Ok(mut f) = fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("ags-shutdown-trace.log"))
        {
            let _ = writeln!(f, "{} {line}", self.now());
            let _ = f.sync_all();
        }
    }

    pub fn trace_boot(&self) {
        self.breadcrumb("boot: platform up, trace working");
    }

    pub fn report(&self) -> String {
        let leaf = |p: &Path| {
            p.file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| p.display().to_string())
        };
        let name = |p: &Option<PathBuf>, absent: &str| match p {
            Some(p) => leaf(p),
            None => absent.to_string(),
        };
        let backlight = match &self.backlight {
            Some(Backlight::Class(dir)) => leaf(dir),
            Some(Backlight::Dispdbg(_)) => "dispdbg".to_string(),
            Some(Backlight::Disp(_)) => "disp".to_string(),
            None => "no backlight".to_string(),
        };
        let motor = match (&self.motor, &self.gpio_motor) {
            (Some(m), _) => format!("motor {}", m.name),
            (None, Some(_)) => "motor gpio".to_string(),
            (None, None) => "no motor".to_string(),
        };
        format!(
            "backlight {} (0 to {}), battery {}, {}, {motor}",
            backlight,
            self.max_brightness,
            name(&self.battery, "no battery"),
            name(&self.rtc, "no rtc"),
        )
    }
}

/// Unloads the Wi-Fi driver, which can hang a power off if it is still up, but gives up
/// waiting after a while so a stuck rmmod does not keep the handheld on.
fn unload_wifi() {
    let Ok(mut rmmod) = Command::new("rmmod").arg(WIFI_MODULE).spawn() else {
        return;
    };
    let until = Instant::now() + WIFI_UNLOAD_WAIT;
    while Instant::now() < until {
        if !matches!(rmmod.try_wait(), Ok(None)) {
            return;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Points stdout and stderr at /dev/null, so nothing is mid-write to the log on the card when
/// the power goes.
fn release_logs() {
    #[cfg(unix)]
    if let Ok(null) = fs::OpenOptions::new().write(true).open("/dev/null") {
        unsafe {
            dup2(null.as_raw_fd(), 1);
            dup2(null.as_raw_fd(), 2);
        }
    }
}

fn ran(what: &str, result: std::io::Result<std::process::ExitStatus>) {
    match result {
        Ok(status) if status.success() => eprintln!("slot: {what} ok"),
        Ok(status) => eprintln!("slot: {what} {status}"),
        Err(e) => eprintln!("slot: {what}: {e}"),
    }
}

pub fn has_bit(mask: &str, bit: u16) -> bool {
    let words: Vec<&str> = mask.split_whitespace().collect();
    let from_end = usize::from(bit) / 64;
    let word = match words.len().checked_sub(from_end + 1).map(|i| words[i]) {
        Some(word) => word,
        None => return false,
    };
    match u64::from_str_radix(word, 16) {
        Ok(w) => w >> (bit % 64) & 1 == 1,
        Err(_) => false,
    }
}

fn is_external_bus(node: &Path) -> bool {
    fs::read_to_string(node.join("device/id/bustype"))
        .ok()
        .and_then(|s| u16::from_str_radix(s.trim(), 16).ok())
        .is_some_and(|bus| bus == 0x0003 || bus == 0x0005)
}

fn has_ff_rumble(node: &Path) -> bool {
    fs::read_to_string(node.join("device/capabilities/ff")).is_ok_and(|ff| has_bit(&ff, FF_RUMBLE))
}

pub fn rumble_node(sysfs: &Path) -> Option<String> {
    // Prefer the handheld's built-in motor (non-USB/non-BT) so an already-plugged USB controller
    // at boot doesn't hijack the internal motor slot; fall back to any FF_RUMBLE node.
    let dir = first_dir(&sysfs.join("class/input"), |node| {
        has_ff_rumble(node) && !is_external_bus(node)
    })
    .or_else(|| first_dir(&sysfs.join("class/input"), has_ff_rumble))?;
    Some(dir.file_name()?.to_string_lossy().into_owned())
}

/// External USB or Bluetooth `EV_FF` (`FF_RUMBLE`) evdev nodes, discovered dynamically as pads
/// are plugged in and unplugged.
pub fn external_rumble_nodes(sysfs: &Path, exclude: Option<&str>) -> Vec<String> {
    let Ok(entries) = fs::read_dir(sysfs.join("class/input")) else {
        return Vec::new();
    };
    let mut nodes: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("event"))
        })
        .collect();
    nodes.sort();
    nodes
        .into_iter()
        .filter(|node| is_external_bus(node) && has_ff_rumble(node))
        .filter_map(|node| node.file_name().map(|n| n.to_string_lossy().into_owned()))
        .filter(|name| exclude != Some(name.as_str()))
        .collect()
}

pub fn motor_change(strength: u16, running: bool) -> Option<bool> {
    match (strength > 0, running) {
        (true, false) => Some(true),
        (false, true) => Some(false),
        _ => None,
    }
}

/// The drive for a rumble of `strength`, between the motor's weakest and the most it is given.
fn motor_microvolts(strength: u16) -> u64 {
    MOTOR_MIN_UV + u64::from(strength) * (MOTOR_MAX_UV - MOTOR_MIN_UV) / u64::from(u16::MAX)
}

struct GpioMotor {
    enable: PathBuf,
    voltage: PathBuf,
    running: bool,
}

impl GpioMotor {
    fn find(sysfs: &Path) -> Option<GpioMotor> {
        let enable = sysfs.join(MOTOR_GPIO);
        let voltage = sysfs.join(MOTOR_VOLTAGE);
        (enable.is_file() && voltage.is_file()).then_some(GpioMotor {
            enable,
            voltage,
            running: false,
        })
    }

    fn set(&mut self, strength: u16) {
        let Some(on) = motor_change(strength, self.running) else {
            return;
        };
        if on {
            if let Err(e) = fs::write(&self.voltage, motor_microvolts(strength).to_string()) {
                eprintln!("slot: rumble {}: {e}", self.voltage.display());
            }
        }
        match fs::write(&self.enable, if on { "1" } else { "0" }) {
            Ok(()) => self.running = on,
            Err(e) => eprintln!("slot: rumble {}: {e}", self.enable.display()),
        }
    }
}

impl Drop for GpioMotor {
    fn drop(&mut self) {
        if self.running {
            let _ = fs::write(&self.enable, "0");
        }
    }
}

/// Sets lcd0's backlight through sunxi disp2's ioctl.
fn disp_backlight(dev: &Path, value: u32) -> std::io::Result<()> {
    #[cfg(not(unix))]
    {
        let _ = (dev, value);
        Ok(())
    }
    #[cfg(unix)]
    {
        let disp = fs::OpenOptions::new().read(true).write(true).open(dev)?;
        let mut args: [c_ulong; 4] = [0, c_ulong::from(value), 0, 0];
        let rc = unsafe { ioctl(disp.as_raw_fd(), DISP_LCD_SET_BRIGHTNESS, args.as_mut_ptr()) };
        if rc < 0 {
            return Err(std::io::Error::last_os_error());
        }
        Ok(())
    }
}

/// The hidraw node of an Xbox Wireless Controller paired over Bluetooth.
pub fn xbox_hidraw(sysfs: &Path) -> Option<String> {
    let dir = first_dir(&sysfs.join("class/hidraw"), |node| {
        fs::read_to_string(node.join("device/uevent"))
            .is_ok_and(|u| u.lines().any(|l| l.starts_with(XBOX_BT)))
    })?;
    Some(dir.file_name()?.to_string_lossy().into_owned())
}

/// The Xbox Wireless Controller's own rumble report, both motors at `strength`, held until the
/// next one, as Linux's hid-microsoft sends it.
pub fn xbox_rumble(strength: u16) -> [u8; 9] {
    let level = (u32::from(strength) * 100 / u32::from(u16::MAX)) as u8;
    [0x03, 0x03, 0, 0, level, level, u8::MAX, 0, u8::MAX]
}

/// A paired Xbox Wireless Controller's motors. Linux 4.9 gives it no force feedback, so they
/// are driven by writing its rumble report to its hidraw node, looked up again each time a
/// rumble starts, as the pad comes and goes.
struct PadMotor {
    sysfs: PathBuf,
    node: Option<fs::File>,
    level: u8,
}

impl PadMotor {
    fn set(&mut self, strength: u16) {
        let report = xbox_rumble(strength);
        if report[4] == self.level {
            return;
        }
        if self.level == 0 {
            self.node = xbox_hidraw(&self.sysfs).and_then(|name| {
                fs::OpenOptions::new()
                    .write(true)
                    .open(Path::new(DEV).join(name))
                    .ok()
            });
        }
        let Some(node) = &mut self.node else {
            return;
        };
        match node.write_all(&report) {
            Ok(()) => self.level = report[4],
            Err(e) => {
                eprintln!("slot: pad rumble: {e}");
                self.node = None;
                self.level = 0;
            }
        }
    }
}

struct FfPadMotors {
    sysfs: PathBuf,
    internal: Option<String>,
    pads: Vec<Motor>,
    strength: u16,
}

impl FfPadMotors {
    fn set(&mut self, strength: u16) {
        if strength == self.strength {
            return;
        }
        let starting = self.strength == 0 && strength > 0;
        if starting {
            for name in external_rumble_nodes(&self.sysfs, self.internal.as_deref()) {
                if self.pads.iter().any(|p| p.name == name) {
                    continue;
                }
                if let Some(motor) = Motor::open_named(&name, strength) {
                    self.pads.push(motor);
                }
            }
        }
        self.pads.retain_mut(|motor| motor.play_strength(strength));
        self.strength = strength;
    }
}

struct Motor {
    node: fs::File,
    name: String,
    id: i16,
    running: bool,
}

#[cfg(unix)]
#[repr(C)]
#[derive(Default)]
struct FfTrigger {
    button: u16,
    interval: u16,
}

#[cfg(unix)]
#[repr(C)]
#[derive(Default)]
struct FfReplay {
    length: u16,
    delay: u16,
}

#[cfg(unix)]
#[repr(C)]
#[derive(Default)]
struct FfRumble {
    strong: u16,
    weak: u16,
}

#[cfg(unix)]
#[repr(C)]
struct FfEffect {
    kind: u16,
    id: i16,
    direction: u16,
    trigger: FfTrigger,
    replay: FfReplay,
    _align: u16,
    rumble: FfRumble,
    _tail: [u8; 28],
}

#[repr(C)]
struct FfEvent {
    sec: i64,
    usec: i64,
    kind: u16,
    code: u16,
    value: i32,
}

#[cfg(unix)]
extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
    fn dup2(old: c_int, new: c_int) -> c_int;
}

fn upload_strength(node: &fs::File, id: i16, strength: u16) -> Option<i16> {
    #[cfg(not(unix))]
    {
        let _ = (node, id, strength);
        None
    }
    #[cfg(unix)]
    {
        let mut effect = FfEffect {
            kind: FF_RUMBLE,
            id,
            direction: 0,
            trigger: FfTrigger::default(),
            replay: FfReplay::default(),
            _align: 0,
            rumble: FfRumble {
                strong: strength,
                weak: strength,
            },
            _tail: [0; 28],
        };
        let rc = unsafe {
            ioctl(
                node.as_raw_fd(),
                EVIOCSFF,
                &mut effect as *mut FfEffect as *mut c_void,
            )
        };
        if rc >= 0 {
            Some(effect.id)
        } else {
            None
        }
    }
}

fn upload(node: &fs::File, id: i16) -> Option<i16> {
    upload_strength(node, id, u16::MAX)
}

impl Motor {
    fn open(sysfs: &Path) -> Option<Motor> {
        let name = rumble_node(sysfs)?;
        Motor::open_named(&name, u16::MAX)
    }

    fn open_named(name: &str, initial_strength: u16) -> Option<Motor> {
        let node = fs::OpenOptions::new()
            .read(true)
            .write(true)
            .open(Path::new(DEV_INPUT).join(name))
            .map_err(|e| eprintln!("slot: rumble {name}: {e}"))
            .ok()?;
        let Some(id) = upload_strength(&node, -1, initial_strength) else {
            eprintln!("slot: rumble {name}: {}", std::io::Error::last_os_error());
            return None;
        };
        Some(Motor {
            node,
            name: name.to_string(),
            id,
            running: false,
        })
    }

    fn play_strength(&mut self, strength: u16) -> bool {
        let on = strength > 0;
        if on {
            match upload_strength(&self.node, self.id, strength)
                .or_else(|| upload_strength(&self.node, -1, strength))
            {
                Some(id) => self.id = id,
                None => return false,
            }
        }
        let ev = FfEvent {
            sec: 0,
            usec: 0,
            kind: EV_FF,
            code: self.id as u16,
            value: i32::from(on),
        };
        let bytes = unsafe {
            std::slice::from_raw_parts(&ev as *const FfEvent as *const u8, size_of::<FfEvent>())
        };
        match (&self.node).write_all(bytes) {
            Ok(()) => {
                self.running = on;
                true
            }
            Err(_) => false,
        }
    }

    fn play(&mut self, on: bool) {
        if on {
            match upload(&self.node, self.id).or_else(|| upload(&self.node, -1)) {
                Some(id) => self.id = id,
                None => eprintln!(
                    "slot: rumble {}: {}",
                    self.name,
                    std::io::Error::last_os_error()
                ),
            }
        }
        let ev = FfEvent {
            sec: 0,
            usec: 0,
            kind: EV_FF,
            code: self.id as u16,
            value: i32::from(on),
        };
        let bytes = unsafe {
            std::slice::from_raw_parts(&ev as *const FfEvent as *const u8, size_of::<FfEvent>())
        };
        match (&self.node).write_all(bytes) {
            Ok(()) => self.running = on,
            Err(e) => eprintln!("slot: rumble: {e}"),
        }
    }
}

impl Drop for Motor {
    fn drop(&mut self) {
        if self.running {
            self.play(false);
        }
    }
}

fn first_dir(parent: &Path, keep: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let mut names: Vec<PathBuf> = fs::read_dir(parent)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    names.sort();
    names.into_iter().find(|p| keep(p))
}

fn is_battery(dir: &Path) -> bool {
    fs::read_to_string(dir.join("type")).is_ok_and(|t| t.trim() == "Battery")
        && dir.join("capacity").is_file()
}

fn read_number(path: &Path) -> Option<u32> {
    fs::read_to_string(path).ok()?.trim().parse().ok()
}

fn charge_at(dir: &Path) -> Charge {
    let Ok(text) = fs::read_to_string(dir.join("status")) else {
        return Charge::Unknown;
    };
    match text.trim() {
        "Charging" => Charge::Charging,
        "Discharging" => Charge::Discharging,
        "Full" => Charge::Full,
        _ => Charge::Unknown,
    }
}

pub const SOUND_CARDS: &str = "/proc/asound/cards";

pub fn usb_card(cards: &str) -> Option<u32> {
    cards.lines().find_map(|line| {
        let (index, rest) = line.trim_start().split_once(' ')?;
        let index = index.parse().ok()?;
        rest.contains("USB-Audio").then_some(index)
    })
}

fn headphones_in(gpio: &str) -> bool {
    gpio.lines()
        .find(|l| l.contains("|Headphone detection"))
        .and_then(|l| l.rsplit_once(')'))
        .is_some_and(|(_, state)| state.split_whitespace().nth(1) == Some("hi"))
}

fn backlight_value(step: u8, max: u32) -> u32 {
    let step = u32::from(step).min(TOP_STEP);
    if step == 0 {
        return 0;
    }
    let t = f64::from(step - 1) / f64::from(TOP_STEP - 1);
    let floor = (f64::from(max) * BACKLIGHT_FLOOR).round().max(1.0);
    let span = f64::from(max) - floor;
    (floor + span * t.powf(BACKLIGHT_CURVE)).round() as u32
}

impl Platform for DevicePlatform {
    fn headphones(&self) -> bool {
        let jack = fs::read_to_string(self.sysfs.join("kernel/debug/gpio"))
            .is_ok_and(|g| headphones_in(&g));
        jack || fs::read_to_string(&self.sound_cards).is_ok_and(|c| usb_card(&c).is_some())
    }

    fn card_read_only(&self) -> bool {
        read_only(&self.root)
    }

    fn card_log(&self) -> Option<PathBuf> {
        Some(PathBuf::from(CARD_LOG))
    }

    fn kernel_lines(&self) -> Vec<String> {
        Command::new("dmesg")
            .output()
            .map(|o| kernel_lines(&String::from_utf8_lossy(&o.stdout)))
            .unwrap_or_default()
    }

    fn suspend(&mut self, timeout: Option<Duration>) -> (crate::WakeReason, u64) {
        crate::suspend::suspend_to_ram(&self.sysfs, timeout)
    }

    fn set_backlight(&mut self, step: u8) {
        let Some(backlight) = &self.backlight else {
            return;
        };
        let value = backlight_value(step, self.max_brightness);
        let write = |file: PathBuf, body: String| {
            if let Err(e) = fs::write(&file, body) {
                eprintln!("slot: {}: {e}", file.display());
            }
        };
        match backlight {
            Backlight::Class(dir) => write(dir.join("brightness"), value.to_string()),
            Backlight::Dispdbg(dir) => {
                write(dir.join("name"), "lcd0".to_string());
                write(dir.join("command"), "setbl".to_string());
                write(dir.join("param"), value.to_string());
                write(dir.join("start"), "1".to_string());
            }
            Backlight::Disp(dev) => {
                if let Err(e) = disp_backlight(dev, value) {
                    eprintln!("slot: {}: {e}", dev.display());
                }
            }
        }
    }

    fn battery(&self) -> Option<Battery> {
        let dir = self.battery.as_ref()?;
        let percent = read_number(&dir.join("capacity"))?;
        Some(Battery {
            percent: percent.min(100) as u8,
            charge: charge_at(dir),
        })
    }

    fn charge(&self) -> Charge {
        self.battery
            .as_ref()
            .map_or(Charge::Unknown, |dir| charge_at(dir))
    }

    fn set_led(&mut self, state: LedState) {
        let Some(led) = &self.led else {
            return;
        };
        match led {
            Led::Multi(dir) => {
                let (r, g, b) = match state {
                    LedState::Off => (0, 0, 0),
                    LedState::Running | LedState::Charged => (0, 255, 0),
                    LedState::Low => (255, 0, 0),
                    LedState::Charging => (255, 140, 0),
                };
                let _ = fs::write(dir.join("multi_intensity"), format!("{r} {g} {b}\n"));
                let _ = fs::write(dir.join("brightness"), "255\n");
            }
            Led::Mono { dir, max } => {
                let on = !matches!(state, LedState::Off | LedState::Low);
                let value = if on { *max } else { 0 };
                let _ = fs::write(dir.join("brightness"), format!("{value}\n"));
            }
        }
    }

    fn restart(&mut self) -> ! {
        self.breadcrumb("restart: reached slot, syncing before the WiFi driver unloads");
        let _ = Command::new("sync").status();
        unload_wifi();
        self.breadcrumb("restart: WiFi driver unloaded or given up on, about to sync");
        let _ = Command::new("sync").status();
        self.breadcrumb("restart: sync returned, about to signal init");
        release_logs();
        let _ = Command::new("reboot").status();
        std::thread::sleep(Duration::from_secs(10));
        std::process::exit(0)
    }

    fn poweroff(&mut self) -> ! {
        self.breadcrumb("poweroff: reached slot, syncing before the WiFi driver unloads");
        let _ = Command::new("sync").status();
        unload_wifi();
        self.breadcrumb("poweroff: WiFi driver unloaded or given up on, about to sync");
        let _ = Command::new("sync").status();
        self.breadcrumb("poweroff: sync returned, about to signal init");
        release_logs();
        let _ = Command::new("poweroff").status();
        std::thread::sleep(Duration::from_secs(10));
        std::process::exit(0)
    }

    fn root(&self) -> &Path {
        &self.root
    }

    fn now(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }

    fn set_clock(&mut self, secs: i64) {
        ran(
            "date",
            Command::new("date").arg(format!("-s@{secs}")).status(),
        );
        ran(
            "hwclock",
            Command::new("hwclock").args(["-w", "-u"]).status(),
        );
    }

    fn relink_adb(&mut self) -> bool {
        let gadget = self.sysfs.join("kernel/config/usb_gadget/g1/UDC");
        if !gadget.is_file() {
            return false;
        }
        let Some(udc) = first_dir(&self.sysfs.join("class/udc"), |_| true) else {
            return false;
        };
        let Some(name) = udc.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            return false;
        };
        let _ = fs::write(&gadget, "\n");
        match fs::write(&gadget, &name) {
            Ok(()) => true,
            Err(e) => {
                eprintln!("slot: adb {}: {e}", gadget.display());
                false
            }
        }
    }

    fn set_rumble(&mut self, strength: u16) {
        self.pad_motor.set(strength);
        self.ff_pads.set(strength);
        if let Some(motor) = &mut self.gpio_motor {
            motor.set(strength);
        }
        let Some(motor) = &mut self.motor else {
            return;
        };
        if let Some(on) = motor_change(strength, motor.running) {
            motor.play(on);
        }
    }
}

pub fn read_only(path: &Path) -> bool {
    fs::read_to_string("/proc/mounts").is_ok_and(|m| read_only_in(&m, path))
}

pub fn kernel_lines(dmesg: &str) -> Vec<String> {
    let lines: Vec<String> = dmesg
        .lines()
        .filter(|l| {
            let l = l.to_ascii_lowercase();
            l.contains("fat-fs")
                || l.contains("ext4-fs error")
                || l.contains("exfat")
                || l.contains("remount")
                || l.contains("i/o error")
                || (l.contains("mmcblk") && (l.contains("error") || l.contains("fail")))
        })
        .map(str::to_owned)
        .collect();
    let skip = lines.len().saturating_sub(KERNEL_LINES);
    lines.into_iter().skip(skip).collect()
}

pub fn read_only_in(mounts: &str, path: &Path) -> bool {
    mounts
        .lines()
        .filter_map(|l| {
            let mut f = l.split_whitespace();
            let point = Path::new(f.nth(1)?);
            let options = f.nth(1)?;
            if path.starts_with(point) {
                Some((point, options))
            } else {
                None
            }
        })
        .max_by_key(|(point, _)| point.as_os_str().len())
        .is_some_and(|(_, options)| options.split(',').any(|o| o == "ro"))
}
