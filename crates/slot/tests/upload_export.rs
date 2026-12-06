use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;

use slot::unzip;
use slot::upload::Upload;
use slot::upload_export::{is_junk, is_withheld, looks_secret, scrub, shot_path, WITHHELD};

fn card() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let w = |rel: &str, body: &[u8]| {
        let p = d.path().join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    };
    w("Saves/GBA/Emerald.srm", b"save");
    w("States/GBA/Emerald.state1", b"state");
    w("Config/romm.conf", b"password=hunter2");
    w("Config/Wifi.conf", b"psk=hunter2");
    w("Config/kiosk.conf", b"secret=hunter2");
    w("Config/wireguard/home.conf", b"PrivateKey=hunter2");
    w("Config/syncthing/key.pem", b"hunter2");
    w("Config/video_mode.ini", b"mode=1");
    w("Config/.settings.tmp.1.2", b"half");
    w("Saves/GBA/Emerald.srm.tmp", b"half");
    w("Games/GBA/Emerald.gba", b"rom");
    w(
        "Logs/slot.log",
        b"started\nromm: login password=hunter2\nGET https://u:p@host/x\nBearer abc\ndone\n",
    );
    w("Logs/crash/core.dump", b"\0\0\0binary");
    w("Logs/leftover.conf", b"token=zzz");
    w("Pictures/Screenshot_2026-01-01_10-00-00.png", b"png1");
    w("Pictures/Screenshot_2026-01-02_10-00-00.png", b"png2");
    w("Pictures/holiday.png", b"not a screenshot");
    d
}

/// One request, and what came back after the headers.
fn get(port: u16, target: &str) -> (String, Vec<u8>) {
    let mut s = TcpStream::connect(("127.0.0.1", port)).unwrap();
    write!(s, "GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    let mut all = Vec::new();
    s.read_to_end(&mut all).unwrap();
    let at = all.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
    (
        String::from_utf8_lossy(&all[..at]).into_owned(),
        all[at + 4..].to_vec(),
    )
}

fn unpack(bytes: &[u8]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    let zip = d.path().join("z.zip");
    std::fs::write(&zip, bytes).unwrap();
    unzip::extract(&zip, &d.path().join("out"), "").unwrap();
    d
}

#[test]
fn the_backup_holds_saves_states_and_config_and_no_junk() {
    let d = card();
    let up = Upload::start(d.path()).unwrap();
    let (head, body) = get(up.port, "/backup.zip");
    assert!(head.starts_with("HTTP/1.1 200"), "{head}");
    assert!(
        head.contains("application/zip") && head.contains("attachment"),
        "{head}"
    );
    let out = unpack(&body);
    let out = out.path().join("out");
    assert_eq!(
        std::fs::read(out.join("Saves/GBA/Emerald.srm")).unwrap(),
        b"save"
    );
    assert_eq!(
        std::fs::read(out.join("States/GBA/Emerald.state1")).unwrap(),
        b"state"
    );
    assert!(out.join("Config/video_mode.ini").exists());
    for gone in [
        "romm.conf",
        "Wifi.conf",
        "kiosk.conf",
        "wireguard",
        "syncthing",
    ] {
        assert!(!out.join("Config").join(gone).exists(), "{gone}");
    }
    assert!(!String::from_utf8_lossy(&body).contains("hunter2"));
    assert!(!out.join("Games").exists() && !out.join("Logs").exists());
    assert!(!out.join("Saves/GBA/Emerald.srm.tmp").exists());
    assert!(!out.join("Config/.settings.tmp.1.2").exists());
}

#[test]
fn the_logs_zip_has_the_logs_and_no_credentials() {
    let d = card();
    let up = Upload::start(d.path()).unwrap();
    let (head, body) = get(up.port, "/logs.zip");
    assert!(head.contains("unslot-logs-"), "{head}");
    let out = unpack(&body);
    let out = out.path().join("out");
    let log = std::fs::read_to_string(out.join("Logs/slot.log")).unwrap();
    assert!(log.contains("started") && log.contains("done"), "{log}");
    for secret in ["hunter2", "u:p@", "abc"] {
        assert!(!log.contains(secret), "{secret} in {log}");
    }
    assert!(!out.join("Logs/leftover.conf").exists());
    assert!(!out.join("Logs/crash/core.dump").exists());
    assert!(!out.join("Config").exists());
    let info = std::fs::read_to_string(out.join("diagnostics.txt")).unwrap();
    assert!(info.starts_with("unslot "), "{info}");
    assert!(!String::from_utf8_lossy(&body).contains("hunter2"));
}

#[test]
fn scrub_drops_the_lines_that_look_like_logins_and_keeps_the_rest() {
    for bad in [
        "password=x",
        "Authorization: Basic abc",
        "wpa psk=abcd",
        "?token=1",
        "fetch http://me:pw@rom.example/api",
        "SSPASSWORD=1",
    ] {
        assert!(looks_secret(bad), "{bad}");
    }
    for fine in ["romm: sync ok", "http://rom.example/a@b", "key=A pressed"] {
        assert!(!looks_secret(fine), "{fine}");
    }
    let out = scrub("a\npassword=1\nb");
    assert!(out.starts_with("a\n") && out.ends_with("\nb") && !out.contains("password"));
}

#[test]
fn screenshots_are_listed_newest_first_and_served_by_name() {
    let d = card();
    let up = Upload::start(d.path()).unwrap();
    let (_, body) = get(up.port, "/screenshots");
    let json = String::from_utf8(body).unwrap();
    let a = json.find("01-02").unwrap();
    let b = json.find("01-01").unwrap();
    assert!(a < b && !json.contains("holiday"), "{json}");
    let (head, body) = get(
        up.port,
        "/screenshot?name=Screenshot_2026-01-01_10-00-00.png",
    );
    assert!(head.contains("image/png"), "{head}");
    assert_eq!(body, b"png1");
}

#[test]
fn nothing_off_the_pictures_shelf_is_served() {
    let d = card();
    let root = d.path();
    for bad in [
        "../Config/romm.conf",
        "..%2FConfig%2Fromm.conf",
        "/etc/passwd",
        "Saves/GBA/Emerald.srm",
        "holiday.png",
        ".Screenshot_x.png",
        "",
    ] {
        assert!(shot_path(root, bad).is_none(), "{bad:?}");
    }
    assert!(shot_path(root, "Screenshot_2026-01-01_10-00-00.png").is_some());
    let up = Upload::start(root).unwrap();
    for target in [
        "/screenshot?name=..%2FConfig%2Fromm.conf",
        "/screenshot?name=../Config/romm.conf",
        "/screenshot?name=Pictures/../Config/romm.conf",
        "/screenshot",
    ] {
        let (head, body) = get(up.port, target);
        assert!(head.starts_with("HTTP/1.1 404"), "{target}: {head}");
        assert!(!String::from_utf8_lossy(&body).contains("hunter2"));
    }
}

#[test]
fn the_page_offers_the_downloads() {
    let d = card();
    let up = Upload::start(d.path()).unwrap();
    let (_, body) = get(up.port, "/");
    let page = String::from_utf8(body).unwrap();
    for want in [
        "/backup.zip",
        "/logs.zip",
        "/screenshots",
        "Wi-Fi passwords and keys are not included",
    ] {
        assert!(page.contains(want), "{want}");
    }
}

#[test]
fn junk_is_what_a_cut_off_write_leaves() {
    for junk in [".x.tmp.1.2", "a.tmp", "a.part", "a~", ".hidden"] {
        assert!(is_junk(junk), "{junk}");
    }
    assert!(!is_junk("Emerald.srm") && Path::new("x").is_relative());
}

#[test]
fn the_withheld_list_covers_files_folders_and_any_case() {
    for rel in WITHHELD {
        assert!(is_withheld(rel), "{rel}");
    }
    assert!(is_withheld("Config/wireguard/home.conf"));
    assert!(is_withheld("config/WIFI.conf"));
    assert!(!is_withheld("Config/wireguard.txt"));
    assert!(!is_withheld("Config/video_mode.ini") && !is_withheld("Saves/GBA/a.srm"));
}
