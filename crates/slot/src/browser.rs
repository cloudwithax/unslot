//! The browser: a program of its own, Servo with unslot's own look, built from the unslot-browser
//! repository. It runs as a port does, with slot gone: the Browser app queues
//! System/browser/launch.sh, which runs `slot --browser`, and slot starts again once it closes.

use std::path::{Path, PathBuf};
use std::process::Command;

use slot_input::Btn;

use crate::input::evdev::{ABS_X, ABS_Y};
use crate::pico8::{controllers_by, ensure_executable, runs_directly, Arch, Pad, DEV, SYS};

/// Where a pack puts it: the binary, the libraries and fonts BaseOS lacks, and launch.sh.
pub const DIR: &str = "System/browser";
pub const BINARY: &str = "unslot-browser";
/// Its bookmarks, history, sign-ins and settings, which an update leaves alone.
pub const DATA: &str = "Config/browser";
pub const DOWNLOADS: &str = "Downloads";

/// The browser takes SDL's names for the letters printed on the buttons.
const BUTTONS: [(&str, Btn); 13] = [
    ("a", Btn::A),
    ("b", Btn::B),
    ("x", Btn::X),
    ("y", Btn::Y),
    ("back", Btn::Select),
    ("start", Btn::Start),
    ("guide", Btn::Menu),
    ("leftshoulder", Btn::L1),
    ("rightshoulder", Btn::R1),
    ("lefttrigger", Btn::L2),
    ("righttrigger", Btn::R2),
    ("leftstick", Btn::L3),
    ("rightstick", Btn::R3),
];
const STICKS: [(&str, usize); 4] = [("leftx", 0), ("lefty", 1), ("rightx", 2), ("righty", 3)];

pub fn installed(root: &Path) -> bool {
    root.join(DIR).join(BINARY).is_file()
}

/// The GUID SDL takes for any pad no other mapping names.
const ANY_PAD: &str = "default,";

/// SDL opens no event node without `ABS_X` and `ABS_Y`, which the H700's own pad lacks: that one
/// goes to it by its js node (`js_nodes`), where SDL reads no GUID to match a mapping by.
fn mapping(pad: &Pad, btn: fn(u16) -> Option<Btn>, stick: Option<[u16; 4]>) -> Option<String> {
    let line = pad.line(btn, stick, &BUTTONS, &STICKS)?;
    if pad.axes.contains(&ABS_X) && pad.axes.contains(&ABS_Y) {
        return Some(line);
    }
    let (_, rest) = line.split_once(',')?;
    Some(format!("{ANY_PAD}{rest}"))
}

/// `pads`, those mapped as `ANY_PAD` by their js node.
fn js_nodes(mut pads: Vec<(PathBuf, String)>, dev: &Path, sys: &Path) -> Vec<(PathBuf, String)> {
    for (node, line) in &mut pads {
        if !line.starts_with(ANY_PAD) {
            continue;
        }
        let device = sys
            .join(node.file_name().unwrap_or_default())
            .join("device");
        let mut names = std::fs::read_dir(device)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.file_name());
        if let Some(js) = names.find(|n| n.to_string_lossy().starts_with("js")) {
            *node = dev.join(js);
        }
    }
    pads
}

/// How the browser is started, with `pads` as SDL is to find and read them.
pub fn command(root: &Path, pads: &[(PathBuf, String)]) -> Command {
    let dir = root.join(DIR);
    let data = root.join(DATA);
    let binary = dir.join(BINARY);
    let mut command = match runs_directly(&binary) {
        true => Command::new(&binary),
        false => {
            let mut loader = Command::new(Arch::Aarch64.loader());
            loader.arg(&binary);
            loader
        }
    };
    command
        .current_dir(&dir)
        .env("LD_LIBRARY_PATH", dir.join("libs"))
        .env("FONTCONFIG_FILE", dir.join("fonts.conf"))
        .env("HOME", &data)
        .env("RETSURF_DATA_DIR", &data)
        .env("RETSURF_DOWNLOAD_DIR", root.join(DOWNLOADS))
        // To Logs/ports.log, with what launch_frontend.sh says of it.
        .env("RETSURF_LOG_FILE", "-");
    if !pads.is_empty() {
        let mappings: Vec<&str> = pads.iter().map(|(_, m)| m.as_str()).collect();
        let nodes: Vec<String> = pads.iter().map(|(n, _)| n.display().to_string()).collect();
        command
            .env("SDL_GAMECONTROLLERCONFIG", mappings.join("\n"))
            .env("SDL_JOYSTICK_DEVICE", nodes.join(":"));
    }
    command
}

/// `slot --browser`, for System/browser/launch.sh: the browser until it closes.
pub fn run(root: &Path) -> i32 {
    if !installed(root) {
        eprintln!("slot: browser: {DIR}/{BINARY} is not on the card");
        return 1;
    }
    for dir in [DATA, DOWNLOADS] {
        let _ = std::fs::create_dir_all(root.join(dir));
    }
    ensure_executable(&root.join(DIR).join(BINARY));
    let (dev, sys) = (Path::new(DEV), Path::new(SYS));
    let pads = js_nodes(controllers_by(dev, sys, mapping), dev, sys);
    match crate::port_volume::run(root, &mut command(root, &pads)) {
        Ok(status) if status.success() => 0,
        Ok(status) => {
            eprintln!("slot: browser: exited with {status}");
            1
        }
        Err(e) => {
            eprintln!("slot: browser: {e}");
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pads_letters_are_the_ones_printed_on_it() {
        let pad = Pad {
            name: "H700 Gamepad".into(),
            keys: vec![0x130, 0x131, 0x132, 0x133, 0x136, 0x137, 0x138],
            axes: vec![0, 1, 3, 4, 0x10, 0x11],
            ..Pad::default()
        };
        let line = mapping(&pad, crate::input::evdev::code_to_btn, Some([0, 1, 3, 4])).unwrap();
        assert!(line.contains(",a:b0,b:b1,"), "{line}");
        assert!(line.contains(",guide:b6,"), "{line}");
        assert!(
            line.contains(",leftx:a0,lefty:a1,rightx:a2,righty:a3,"),
            "{line}"
        );
    }

    #[test]
    fn a_pad_without_x_and_y_goes_by_its_js_node() {
        let pad = Pad {
            name: "ANBERNIC-keys".into(),
            keys: vec![0x130, 0x131],
            axes: vec![2, 3, 4, 5, 0x10, 0x11],
            ..Pad::default()
        };
        let line = mapping(&pad, crate::input::evdev::code_to_btn, Some([2, 3, 4, 5])).unwrap();
        assert!(line.starts_with("default,ANBERNIC-keys,a:b0,"), "{line}");
        let sys = std::env::temp_dir().join(format!("slot-browser-js-{}", std::process::id()));
        std::fs::create_dir_all(sys.join("event1/device/js0")).unwrap();
        let dev = Path::new("/dev/input");
        let pads = vec![
            (dev.join("event1"), line),
            (dev.join("event3"), "0300,Other,".to_string()),
        ];
        let nodes: Vec<_> = js_nodes(pads, dev, &sys).into_iter().map(|p| p.0).collect();
        std::fs::remove_dir_all(&sys).unwrap();
        assert_eq!(nodes, [dev.join("js0"), dev.join("event3")]);
    }

    #[test]
    fn it_keeps_its_data_off_system_and_loads_the_libraries_beside_it() {
        let root = Path::new("/card");
        let pads = [(PathBuf::from("/dev/input/event1"), "line".to_string())];
        let command = command(root, &pads);
        let env = |name: &str| {
            command
                .get_envs()
                .find(|(k, _)| *k == name)
                .and_then(|(_, v)| v)
                .map(|v| v.to_string_lossy().into_owned())
        };
        assert_eq!(env("RETSURF_DATA_DIR").unwrap(), "/card/Config/browser");
        assert_eq!(env("LD_LIBRARY_PATH").unwrap(), "/card/System/browser/libs");
        assert_eq!(env("SDL_JOYSTICK_DEVICE").unwrap(), "/dev/input/event1");
        assert!(crate::upload_export::is_withheld("Config/browser/cookies"));
    }
}
