use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slot_input::{Btn, InputSource, Millis, RawEvent};
use slot_retro::Sticks;

use super::evdev::{
    code_to_btn, decode, device_name, is_pad, is_trimui_pad, is_two_axis_dpad, pad_code_to_btn,
    pad_to_raw, pick_devices, to_raw, trigger_axes_for_pad, trimui_code_to_btn, trimui_to_raw, Ev,
    Hat, Triggers, ABS_LSX, ABS_LSY, ABS_RZ, ABS_X, ABS_Y, ABS_Z, EVENT_BYTES, EV_ABS, EV_KEY,
    EV_SYN,
};
use super::stick::{layout, Range, StickNode};
use super::trace;

const DEV: &str = "/dev/input";
const SYS: &str = "/sys/class/input";
const PSY: &str = "/sys/class/power_supply";
const XPAD_NEW_ID: &str = "/sys/bus/usb/drivers/xpad/new_id";

/// Modern X-Input USB controllers that post-date Linux 4.9's built-in `xpad` table.
const EXTRA_XPAD_IDS: &[&str] = &[
    "045e 0b12", // Xbox Series X|S Controller (wired)
    "045e 0b00", // Xbox Elite Series 2 (wired)
    "045e 02ea", // Xbox One S (wired)
    "2dc8 3106", // 8BitDo Ultimate / Pro 2 Wired (X-Input)
    "2dc8 3109", // 8BitDo Ultimate C Wired
    "2dc8 310a", // 8BitDo Ultimate 2.4G Dongle
    "2dc8 3010", // 8BitDo Ultimate 2C Wired
    "2dc8 3016", // 8BitDo Ultimate 2C Wireless 2.4G
    "2dc8 6001", // 8BitDo SN30 Pro / Pro+ Wired
    "20d6 a711", // PowerA Xbox Wired
    "0e6f 02b3", // PDP Xbox Wired
    "3537 1010", // GameSir Nova Lite / G7 Wired
];

const LID_POLL_MS: Millis = 150;

pub struct DeviceInput {
    pending: Arc<Mutex<EventQueue>>,
    sticks: Arc<Mutex<StickPool>>,
    steers: Arc<AtomicBool>,
    hall: Option<PathBuf>,
    lid_shut: Option<bool>,
    next_lid_poll: Millis,
    menu_dpad_display: bool,
}

/// Per-node stick readings so handheld ADC noise never clobbers a plugged-in USB/BT controller,
/// and disconnecting a controller cleanly clears only its own axes.
#[derive(Default)]
struct StickPool {
    nodes: HashMap<PathBuf, Sticks>,
}

impl StickPool {
    fn register(&mut self, node: PathBuf) {
        self.nodes.entry(node).or_insert([0; 4]);
    }

    fn set(&mut self, node: &Path, values: Sticks) {
        self.nodes.insert(node.to_path_buf(), values);
    }

    fn remove(&mut self, node: &Path) {
        self.nodes.remove(node);
    }

    fn has_stick(&self) -> bool {
        !self.nodes.is_empty()
    }

    fn combined(&self) -> Sticks {
        let mut out = [0i16; 4];
        for values in self.nodes.values() {
            for i in 0..4 {
                if values[i].unsigned_abs() > out[i].unsigned_abs() {
                    out[i] = values[i];
                }
            }
        }
        out
    }
}

/// Events waiting for the main loop, deduplicated across evdev nodes so two nodes reporting the
/// same physical key (e.g. `ANBERNIC-keys` and `dierct-keys-polled`) emit one press and one
/// release.
#[derive(Default)]
struct EventQueue {
    events: Vec<RawEvent>,
    counts: [u8; 32],
}

impl EventQueue {
    fn push(&mut self, held: &mut Vec<Btn>, ev: RawEvent) {
        match ev {
            RawEvent::Down(btn) => {
                if !held.contains(&btn) {
                    held.push(btn);
                    let slot = &mut self.counts[btn as usize];
                    if *slot == 0 {
                        self.events.push(RawEvent::Down(btn));
                    }
                    *slot = slot.saturating_add(1);
                }
            }
            RawEvent::Up(btn) => {
                if let Some(i) = held.iter().position(|&b| b == btn) {
                    held.swap_remove(i);
                    let slot = &mut self.counts[btn as usize];
                    *slot = slot.saturating_sub(1);
                    if *slot == 0 {
                        self.events.push(RawEvent::Up(btn));
                    }
                }
            }
        }
    }

    fn release_all(&mut self, held: &mut Vec<Btn>) {
        for btn in held.drain(..) {
            let slot = &mut self.counts[btn as usize];
            *slot = slot.saturating_sub(1);
            if *slot == 0 {
                self.events.push(RawEvent::Up(btn));
            }
        }
    }

    fn drain(&mut self) -> Vec<RawEvent> {
        std::mem::take(&mut self.events)
    }
}

impl DeviceInput {
    pub fn open(root: &Path) -> Self {
        seed_xpad_ids();
        DeviceInput::open_in_watching(Path::new(DEV), Path::new(SYS), root, trace::enabled(), true)
    }

    pub fn open_in(dev: &Path, sys: &Path, root: &Path, trace: bool) -> Self {
        DeviceInput::open_in_watching(dev, sys, root, trace, false)
    }

    /// With `watch`, nodes that turn up later, a Bluetooth or USB pad say, are opened as they
    /// appear.
    fn open_in_watching(dev: &Path, sys: &Path, root: &Path, trace: bool, watch: bool) -> Self {
        let trace = trace.then(|| Trace::start(root, dev, sys)).flatten();
        let target = crate::baseos::var("BASEOS_TARGET");
        let readers = Readers {
            dev: dev.to_path_buf(),
            sys: sys.to_path_buf(),
            pending: Arc::new(Mutex::new(EventQueue::default())),
            sticks: Arc::new(Mutex::new(StickPool::default())),
            steers: Arc::new(AtomicBool::new(false)),
            open: Arc::new(Mutex::new(HashSet::new())),
            right_stick: right_stick(target.as_deref()),
            trace,
        };
        readers.open_new();
        if watch {
            let watcher = readers.clone();
            let spawned = std::thread::Builder::new()
                .name("slot-input-watch".into())
                .spawn(move || loop {
                    std::thread::sleep(WATCH_EVERY);
                    watcher.open_new();
                });
            if let Err(e) = spawned {
                eprintln!("slot: input: watch: {e}");
            }
        }
        DeviceInput {
            pending: readers.pending,
            sticks: readers.sticks,
            steers: readers.steers,
            hall: find_hall(Path::new(PSY)),
            lid_shut: None,
            next_lid_poll: 0,
            menu_dpad_display: menu_dpad_display(target.as_deref()),
        }
    }
}

/// How often the input nodes are looked over for one that has just turned up.
const WATCH_EVERY: Duration = Duration::from_secs(2);

/// What every node's reader thread shares, and which nodes have one.
#[derive(Clone)]
struct Readers {
    dev: PathBuf,
    sys: PathBuf,
    pending: Arc<Mutex<EventQueue>>,
    sticks: Arc<Mutex<StickPool>>,
    steers: Arc<AtomicBool>,
    open: Arc<Mutex<HashSet<PathBuf>>>,
    right_stick: bool,
    trace: Option<Arc<Trace>>,
}

impl Readers {
    /// Starts a reader on each wanted node that has none yet.
    fn open_new(&self) {
        for node in pick_devices(&self.dev, &self.sys) {
            if !self
                .open
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .insert(node.clone())
            {
                continue;
            }
            eprintln!(
                "slot: input {} ({})",
                node.display(),
                device_name(&self.sys, &node)
            );
            quicken_poll(&self.sys, &node);
            let kind = if is_trimui_pad(&self.sys, &node) {
                Kind::Trimui
            } else if is_pad(&self.sys, &node) {
                Kind::Pad
            } else {
                Kind::Handheld
            };
            let abs = abs_caps(&self.sys, &node);
            let two_axis_dpad = kind == Kind::Pad && is_two_axis_dpad(&abs);
            let axes = if two_axis_dpad { None } else { layout(&abs) };
            if let Some(axes) = axes {
                eprintln!("slot: input {}: sticks on {axes:?}", node.display());
            } else if two_axis_dpad {
                eprintln!(
                    "slot: input {}: 2-axis digital d-pad on X/Y",
                    node.display()
                );
            }
            let shared = self.clone();
            let name = node.display().to_string();
            let reader_node = node.clone();
            let spawned = std::thread::Builder::new()
                .name(format!("slot-input-{name}"))
                .spawn(move || {
                    // A pad has both its sticks, whichever model it is paired with.
                    let right = shared.right_stick || kind == Kind::Pad;
                    let sticks = axes.map(|axes| (axes, right, shared.sticks.clone()));
                    read_node(
                        &reader_node,
                        kind,
                        &abs,
                        two_axis_dpad,
                        &shared.pending,
                        sticks,
                        &shared.steers,
                        shared.trace.as_deref(),
                    );
                    // The node went away, a pad switched off or unplugged; it is opened afresh if
                    // it comes back.
                    shared
                        .open
                        .lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .remove(&reader_node);
                });
            if let Err(e) = spawned {
                eprintln!("slot: input {name}: {e}");
                self.open
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .remove(&node);
            }
        }
    }
}

/// Registers modern X-Input USB controller VID/PIDs with Linux 4.9's `xpad` driver when writable.
fn seed_xpad_ids() {
    let path = Path::new(XPAD_NEW_ID);
    if !path.exists() {
        return;
    }
    for id in EXTRA_XPAD_IDS {
        let _ = std::fs::write(path, format!("{id}\n"));
    }
}

const POLL_MS: u32 = 10;

/// Whose buttons a node carries, which says how its codes read.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
enum Kind {
    /// The handheld's own, Anbernic's codes.
    Handheld,
    /// A TrimUI handheld's own, through trimui_inputd's pad.
    Trimui,
    /// One paired or plugged in.
    Pad,
}

fn quicken_poll(sys: &Path, node: &Path) {
    let Some(name) = node.file_name() else {
        return;
    };
    let attr = sys.join(name).join("device/poll");
    let Some(now) = std::fs::read_to_string(&attr)
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
    else {
        return;
    };
    if now > POLL_MS {
        match std::fs::write(&attr, POLL_MS.to_string()) {
            Ok(()) => eprintln!(
                "slot: input {}: poll {now} ms -> {POLL_MS} ms",
                node.display()
            ),
            Err(e) => eprintln!("slot: input {}: poll: {e}", node.display()),
        }
    }
}

/// The `abs` capability bitmap string for a node, or empty if absent.
fn abs_caps(sys: &Path, node: &Path) -> String {
    let Some(name) = node.file_name() else {
        return String::new();
    };
    std::fs::read_to_string(sys.join(name).join("device/capabilities/abs")).unwrap_or_default()
}

type StickOut = ([u16; 4], bool, Arc<Mutex<StickPool>>);

#[allow(clippy::too_many_arguments)]
fn read_node(
    node: &Path,
    kind: Kind,
    abs: &str,
    two_axis_dpad: bool,
    queue: &Mutex<EventQueue>,
    sticks: Option<StickOut>,
    steers: &AtomicBool,
    trace: Option<&Trace>,
) {
    let label = node
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| node.display().to_string());
    let mut hat = Hat::default();
    let mut held = Vec::new();
    let mut file = match File::open(node) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("slot: input {}: {e}", node.display());
            return;
        }
    };
    let stick_axes = sticks.as_ref().map(|(axes, _, _)| *axes);
    let mut sticks = sticks.map(|(axes, right, out)| {
        let ranges = axes.map(|code| {
            let range = abs_range(&file, code);
            eprintln!("slot: input {}: axis {code:#x} {range:?}", node.display());
            range
        });
        out.lock()
            .unwrap_or_else(|e| e.into_inner())
            .register(node.to_path_buf());
        (StickNode::new(axes, ranges, right), out)
    });
    let mut dpad_axes = two_axis_dpad.then(|| {
        let axes = [ABS_X, ABS_Y, ABS_X, ABS_Y];
        let ranges = [
            abs_range(&file, ABS_X),
            abs_range(&file, ABS_Y),
            Range::new(-1800, 1800, 0),
            Range::new(-1800, 1800, 0),
        ];
        StickNode::new(axes, ranges, false)
    });
    let trigger_axes = match kind {
        Kind::Handheld => None,
        Kind::Trimui => Some([ABS_Z, ABS_RZ]),
        Kind::Pad => trigger_axes_for_pad(abs, stick_axes),
    };
    if let Some(codes) = trigger_axes {
        eprintln!("slot: input {}: triggers on {codes:?}", node.display());
    }
    let mut triggers = trigger_axes.map(|codes| {
        let ranges = codes.map(|code| {
            let r = abs_range(&file, code);
            (r.min, r.max)
        });
        Triggers::on_ranges(codes, ranges)
    });
    let mut buf = [0u8; EVENT_BYTES * 16];
    loop {
        let read = match file.read(&mut buf) {
            // Regular files in tests end with Ok(0); real Linux evdev char devices signal unplug
            // with Err(ENODEV), which breaks below to release held buttons and clear stick axes.
            Ok(0) => return,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                eprintln!("slot: input {}: {e}", node.display());
                break;
            }
        };
        let mut events = Vec::new();
        for ev in buf[..read].chunks_exact(EVENT_BYTES).filter_map(decode) {
            if let Some(trace) = trace {
                trace.event(&label, kind, ev);
            }
            if (ev.kind == EV_KEY && ev.value == 1) || (ev.kind == EV_ABS && ev.value != 0) {
                crate::latency::read();
            }
            if let Some(dpad) = dpad_axes.as_mut() {
                if dpad.feed(ev) {
                    let values = dpad.values();
                    hat.steer_with_stick(true);
                    for (code, value) in [(ABS_LSX, values[0]), (ABS_LSY, values[1])] {
                        events.extend(hat.feed(Ev {
                            kind: EV_ABS,
                            code,
                            value: i32::from(value),
                        }));
                    }
                    continue;
                }
            }
            if let Some((stick_node, out)) = sticks.as_mut() {
                if stick_node.feed(ev) {
                    let values = stick_node.values();
                    out.lock()
                        .unwrap_or_else(|e| e.into_inner())
                        .set(node, values);
                    // The left stick also stands in for the d-pad while that is on.
                    hat.steer_with_stick(steers.load(Ordering::Relaxed));
                    for (code, value) in [(ABS_LSX, values[0]), (ABS_LSY, values[1])] {
                        events.extend(hat.feed(Ev {
                            kind: EV_ABS,
                            code,
                            value: i32::from(value),
                        }));
                    }
                    continue;
                }
            }
            match ev.kind {
                // A trigger's axis is not the hat's, though a pad's left trigger (ABS_Z, 0x02)
                // shares its code with the synthetic ABS_LSX code used for stick steering above.
                EV_ABS => match triggers.as_mut() {
                    Some(t) if t.takes(ev.code) => events.extend(t.feed(ev)),
                    _ => events.extend(hat.feed_hat(ev)),
                },
                _ => events.extend(match kind {
                    Kind::Handheld => to_raw(ev),
                    Kind::Trimui => trimui_to_raw(ev),
                    Kind::Pad => pad_to_raw(ev),
                }),
            }
        }
        if events.is_empty() {
            continue;
        }
        let mut q = queue.lock().unwrap_or_else(|e| e.into_inner());
        for ev in events {
            q.push(&mut held, ev);
        }
    }
    // Always release any held buttons and clear this node's stick axes on disconnect or EOF.
    queue
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .release_all(&mut held);
    if let Some((_, out)) = sticks {
        out.lock().unwrap_or_else(|e| e.into_inner()).remove(node);
    }
}

struct Trace {
    out: Mutex<File>,
    began: Instant,
}

impl Trace {
    fn start(root: &Path, dev: &Path, sys: &Path) -> Option<Arc<Trace>> {
        let dir = crate::root::logs_dir(root);
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join(trace::TRACE_FILE);
        let mut file = match File::create(&path) {
            Ok(f) => f,
            Err(e) => {
                eprintln!("slot: {}: {e}", path.display());
                return None;
            }
        };
        for line in trace::survey(dev, sys) {
            let _ = writeln!(file, "{line}");
        }
        let _ = writeln!(file, "--");
        let _ = file.flush();
        Some(Arc::new(Trace {
            out: Mutex::new(file),
            began: Instant::now(),
        }))
    }

    fn event(&self, node: &str, kind: Kind, ev: Ev) {
        if ev.kind == EV_SYN {
            return;
        }
        let mapped = (ev.kind == EV_KEY)
            .then(|| match kind {
                Kind::Handheld => code_to_btn(ev.code),
                Kind::Trimui => trimui_code_to_btn(ev.code),
                Kind::Pad => pad_code_to_btn(ev.code),
            })
            .flatten();
        let line = trace::event_line_mapped(node, self.began.elapsed().as_millis(), ev, mapped);
        let mut out = self.out.lock().unwrap_or_else(|e| e.into_inner());
        let _ = writeln!(out, "{line}");
        let _ = out.flush();
    }
}

impl DeviceInput {
    /// Whether the left stick presses the d-pad as well.
    pub fn steer_with_stick(&self, on: bool) {
        self.steers.store(on, Ordering::Relaxed);
    }

    /// Whether any currently connected input node has an analog stick (handheld or external pad).
    pub fn has_stick(&self) -> bool {
        self.sticks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .has_stick()
    }

    fn read_lid(&self) -> Option<bool> {
        let raw = std::fs::read_to_string(self.hall.as_ref()?).ok()?;
        match raw.trim() {
            "0" => Some(true),
            "1" => Some(false),
            _ => None,
        }
    }
}

impl InputSource for DeviceInput {
    fn poll(&mut self, now: Millis) -> Vec<RawEvent> {
        let mut out = self
            .pending
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .drain();
        if self.hall.is_some() && now >= self.next_lid_poll {
            self.next_lid_poll = now + LID_POLL_MS;
            if let Some(shut) = self.read_lid() {
                if self.lid_shut != Some(shut) {
                    self.lid_shut = Some(shut);
                    out.push(if shut {
                        RawEvent::Down(Btn::Lid)
                    } else {
                        RawEvent::Up(Btn::Lid)
                    });
                }
            }
        }
        out
    }

    fn menu_dpad_display(&self) -> bool {
        self.menu_dpad_display
    }

    fn sticks(&self) -> [i16; 4] {
        self.sticks
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .combined()
    }
}

/// An axis's range from the kernel, and where it reads now. ROCKNIX's driver reports ±1800, so
/// that is the guess for a kernel that will not say.
fn abs_range(file: &File, code: u16) -> Range {
    match absinfo(file, code) {
        Some((value, min, max)) if max > min => Range::new(min, max, value),
        _ => Range::new(-1800, 1800, 0),
    }
}

/// `EVIOCGABS`: the axis's value, minimum and maximum.
#[cfg(unix)]
fn absinfo(file: &File, code: u16) -> Option<(i32, i32, i32)> {
    use std::os::unix::io::AsRawFd;
    // _IOR('E', 0x40 + code, struct input_absinfo), six i32s.
    let request = 0x8018_4540u64 + u64::from(code);
    let mut info = [0i32; 6];
    let rc = unsafe { libc::ioctl(file.as_raw_fd(), request as _, info.as_mut_ptr()) };
    if rc == 0 {
        Some((info[0], info[1], info[2]))
    } else {
        None
    }
}

#[cfg(not(unix))]
fn absinfo(_file: &File, _code: u16) -> Option<(i32, i32, i32)> {
    None
}

/// Whether the model has a second stick. The RG40XX V has only the left one; its right channels
/// read nothing worth passing on.
fn right_stick(target: Option<&str>) -> bool {
    target.map(str::trim) != Some("rg40xxv")
}

fn find_hall(psy: &Path) -> Option<PathBuf> {
    let mut supplies: Vec<PathBuf> = std::fs::read_dir(psy)
        .ok()?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    supplies.sort();
    supplies
        .into_iter()
        .map(|d| d.join("hallkey"))
        .find(|p| p.is_file())
}

fn menu_dpad_display(target: Option<&str>) -> bool {
    target.map(str::trim) == Some("rg34xx")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(sys: &Path, dev: &Path, name: &str, events: &[u8]) {
        let caps = sys.join(name).join("device/capabilities");
        std::fs::create_dir_all(&caps).unwrap();
        std::fs::write(
            caps.join("key"),
            "1000000000000 0 0 0 0
",
        )
        .unwrap();
        std::fs::write(
            sys.join(name).join("device/name"),
            "pad
",
        )
        .unwrap();
        std::fs::write(dev.join(name), events).unwrap();
    }

    fn press_a() -> Vec<u8> {
        let mut ev = vec![0u8; EVENT_BYTES];
        ev[16..18].copy_from_slice(&EV_KEY.to_le_bytes());
        ev[18..20].copy_from_slice(&0x130u16.to_le_bytes());
        ev[20..24].copy_from_slice(&1i32.to_le_bytes());
        ev
    }

    #[test]
    fn a_pad_that_turns_up_later_is_read_once_it_does() {
        let d = tempfile::tempdir().unwrap();
        let (dev, sys) = (d.path().join("dev"), d.path().join("sys"));
        std::fs::create_dir_all(&dev).unwrap();
        node(&sys, &dev, "event1", &[]);
        let readers = Readers {
            dev: dev.clone(),
            sys: sys.clone(),
            pending: Arc::new(Mutex::new(EventQueue::default())),
            sticks: Arc::new(Mutex::new(StickPool::default())),
            steers: Arc::new(AtomicBool::new(false)),
            open: Arc::new(Mutex::new(HashSet::new())),
            right_stick: true,
            trace: None,
        };
        readers.open_new();
        node(&sys, &dev, "event5", &press_a());
        readers.open_new();
        let deadline = Instant::now() + Duration::from_secs(2);
        while readers.pending.lock().unwrap().events.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        let events = readers.pending.lock().unwrap().events.clone();
        assert_eq!(
            events.first().copied(),
            Some(RawEvent::Down(Btn::A)),
            "the pad that turned up later was never read: {events:?}"
        );
    }

    #[test]
    fn a_bluetooth_pad_is_read_by_its_own_letters() {
        let d = tempfile::tempdir().unwrap();
        let (dev, sys) = (d.path().join("dev"), d.path().join("sys"));
        std::fs::create_dir_all(&dev).unwrap();
        node(&sys, &dev, "event5", &press_a());
        std::fs::create_dir_all(sys.join("event5/device/id")).unwrap();
        std::fs::write(sys.join("event5/device/id/bustype"), "0005\n").unwrap();
        let readers = Readers {
            dev,
            sys,
            pending: Arc::new(Mutex::new(EventQueue::default())),
            sticks: Arc::new(Mutex::new(StickPool::default())),
            steers: Arc::new(AtomicBool::new(false)),
            open: Arc::new(Mutex::new(HashSet::new())),
            right_stick: true,
            trace: None,
        };
        readers.open_new();
        let deadline = Instant::now() + Duration::from_secs(2);
        while readers.pending.lock().unwrap().events.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        let events = readers.pending.lock().unwrap().events.clone();
        assert_eq!(
            events.first().copied(),
            Some(RawEvent::Down(Btn::A)),
            "the pad's A was not read as A: {events:?}"
        );
    }

    #[test]
    fn stick_pool_preserves_usb_pad_against_handheld_zeroes_and_clears_on_unplug() {
        let mut pool = StickPool::default();
        let built_in = PathBuf::from("/dev/input/event1");
        let usb_pad = PathBuf::from("/dev/input/event5");
        pool.set(&built_in, [0, 0, 0, 0]);
        pool.set(&usb_pad, [28000, -15000, 0, 30000]);
        assert_eq!(pool.combined(), [28000, -15000, 0, 30000]);
        // Handheld ADC jitter at 0 must never clobber the USB pad.
        pool.set(&built_in, [0, 0, 0, 0]);
        assert_eq!(pool.combined(), [28000, -15000, 0, 30000]);
        // Unplugging the USB pad immediately clears its axes.
        pool.remove(&usb_pad);
        assert_eq!(pool.combined(), [0, 0, 0, 0]);
    }

    #[test]
    fn overlapping_nodes_emit_one_press_and_one_release() {
        let mut q = EventQueue::default();
        let (mut node1, mut node2) = (Vec::new(), Vec::new());
        q.push(&mut node1, RawEvent::Down(Btn::VolUp));
        q.push(&mut node2, RawEvent::Down(Btn::VolUp));
        q.push(&mut node1, RawEvent::Up(Btn::VolUp));
        q.push(&mut node2, RawEvent::Up(Btn::VolUp));
        assert_eq!(
            q.drain(),
            [RawEvent::Down(Btn::VolUp), RawEvent::Up(Btn::VolUp)]
        );

        // If one node disconnects while holding a button, release_all frees it cleanly.
        q.push(&mut node1, RawEvent::Down(Btn::A));
        q.release_all(&mut node1);
        assert_eq!(q.drain(), [RawEvent::Down(Btn::A), RawEvent::Up(Btn::A)]);
    }

    #[test]
    fn only_the_one_stick_rg40xx_v_leaves_its_right_stick_at_rest() {
        assert!(!right_stick(Some("rg40xxv")));
        for target in [Some("rg40xxh"), Some("rg34xxsp"), Some("rgcubexx"), None] {
            assert!(right_stick(target), "{target:?}");
        }
    }

    #[test]
    fn only_the_rg34xx_baseos_target_enables_the_menu_dpad_display_gesture() {
        for (target, want) in [
            (Some("rg34xx"), true),
            (Some("rg34xxsp"), false),
            (Some("rg35xxsp"), false),
            (Some("rg35xxh"), false),
            (Some(""), false),
            (None, false),
        ] {
            assert_eq!(menu_dpad_display(target), want, "{target:?}");
        }
    }
}
