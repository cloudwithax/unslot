use std::path::Path;

use slot::patch::{apply, find, is_patch, prepare_in, MAX_ROM};
use slot_store::Platform;

fn crc(b: &[u8]) -> u32 {
    crc32fast::hash(b)
}

/// A number as BPS and UPS write them.
fn num(mut n: u64) -> Vec<u8> {
    let mut out = Vec::new();
    loop {
        let x = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            out.push(0x80 | x);
            return out;
        }
        out.push(x);
        n -= 1;
    }
}

fn footer(mut patch: Vec<u8>, source: &[u8], target: &[u8]) -> Vec<u8> {
    patch.extend(crc(source).to_le_bytes());
    patch.extend(crc(target).to_le_bytes());
    let own = crc(&patch);
    patch.extend(own.to_le_bytes());
    patch
}

const SOURCE: &[u8] = b"ABCDEFGH";
const TARGET: &[u8] = b"ABCDxyzHxyzHBC";

fn bps() -> Vec<u8> {
    let mut p = b"BPS1".to_vec();
    p.extend(num(SOURCE.len() as u64));
    p.extend(num(TARGET.len() as u64));
    p.extend(num(0));
    // Read four of the game's own bytes, three new ones, one more of the game's.
    p.extend(num(3 << 2));
    p.extend(num((2 << 2) | 1));
    p.extend(b"xyz");
    p.extend(num(0));
    // Copy four from what has been written (from 4), then two from the game (from 1).
    p.extend(num((3 << 2) | 3));
    p.extend(num(4 << 1));
    p.extend(num((1 << 2) | 2));
    p.extend(num(1 << 1));
    footer(p, SOURCE, TARGET)
}

fn ups() -> Vec<u8> {
    let input = [1u8, 2, 3, 4];
    let output = [1u8, 0xff, 3, 4, 9];
    let mut p = b"UPS1".to_vec();
    p.extend(num(4));
    p.extend(num(5));
    p.extend(num(1));
    p.extend([2 ^ 0xff, 0]);
    p.extend(num(1));
    p.extend([9, 0]);
    footer(p, &input, &output)
}

#[test]
fn ips_writes_runs_grows_and_truncates() {
    let mut p = b"PATCH".to_vec();
    p.extend([0, 0, 2, 0, 2]);
    p.extend(b"ab");
    // A run of six 'z' from 5, which takes the game to eleven bytes.
    p.extend([0, 0, 5, 0, 0, 0, 6, b'z']);
    p.extend(b"EOF");
    p.extend([0, 0, 10]);
    let out = apply(&p, &[0u8; 8]).unwrap();
    assert_eq!(out, b"\0\0ab\0zzzzz");
}

#[test]
fn ips_without_truncation_keeps_the_growth() {
    let mut p = b"PATCH".to_vec();
    p.extend([0, 0, 6, 0, 0, 0, 4, 7]);
    p.extend(b"EOF");
    let out = apply(&p, &[1u8; 8]).unwrap();
    assert_eq!(out, [1, 1, 1, 1, 1, 1, 7, 7, 7, 7]);
}

#[test]
fn bps_applies_all_four_actions() {
    assert_eq!(apply(&bps(), SOURCE).unwrap(), TARGET);
}

#[test]
fn bps_refuses_the_wrong_game() {
    let err = apply(&bps(), b"ABCDEFGX").unwrap_err();
    assert!(err.0.contains("different version"), "{err}");
}

#[test]
fn bps_refuses_a_damaged_patch() {
    let mut p = bps();
    p[8] ^= 1;
    assert!(apply(&p, SOURCE).unwrap_err().0.contains("damaged"));
}

#[test]
fn ups_xors_and_resizes() {
    assert_eq!(apply(&ups(), &[1, 2, 3, 4]).unwrap(), [1, 0xff, 3, 4, 9]);
}

#[test]
fn ups_refuses_the_wrong_game() {
    assert!(apply(&ups(), &[1, 2, 3, 5]).is_err());
}

#[test]
fn something_else_is_not_a_patch() {
    assert!(apply(b"nope", b"rom").is_err());
    assert!(apply(b"BPS1", b"rom").is_err());
}

#[test]
fn extensions_are_patches_in_any_case() {
    assert!(is_patch(Path::new("a.IPS")));
    assert!(is_patch(Path::new("a.bps")));
    assert!(is_patch(Path::new("a.Ups")));
    assert!(!is_patch(Path::new("a.gba")));
}

#[test]
fn a_patch_beside_the_game_is_found_by_its_name() {
    let d = tempfile::tempdir().unwrap();
    let rom = d.path().join("Hack.gba");
    std::fs::write(&rom, b"x").unwrap();
    assert_eq!(find(&rom), None);
    std::fs::write(d.path().join("Other.ips"), b"x").unwrap();
    assert_eq!(find(&rom), None);
    std::fs::write(d.path().join("hack.IPS"), b"x").unwrap();
    assert_eq!(find(&rom), Some(d.path().join("hack.IPS")));
    std::fs::write(d.path().join("Hack.bps"), b"x").unwrap();
    assert_eq!(find(&rom), Some(d.path().join("Hack.bps")));
}

#[test]
fn a_patched_copy_keeps_the_games_name_and_goes_when_dropped() {
    let d = tempfile::tempdir().unwrap();
    let rom = d.path().join("Game.gba");
    std::fs::write(&rom, SOURCE).unwrap();
    std::fs::write(d.path().join("Game.bps"), bps()).unwrap();
    let base = d.path().join("tmp");
    let patched = prepare_in(&base, &rom, Platform::Gba).unwrap().unwrap();
    assert_eq!(patched.path.file_name().unwrap(), "Game.gba");
    assert_eq!(std::fs::read(&patched.path).unwrap(), TARGET);
    assert_eq!(
        std::fs::read(&rom).unwrap(),
        SOURCE,
        "the game on the card is left as it is"
    );
    drop(patched);
    assert!(!base.exists());
}

#[test]
fn a_patch_for_another_game_stops_the_launch_with_a_reason() {
    let d = tempfile::tempdir().unwrap();
    let rom = d.path().join("Game.gba");
    std::fs::write(&rom, b"ABCDEFGX").unwrap();
    std::fs::write(d.path().join("Game.bps"), bps()).unwrap();
    let err = match prepare_in(&d.path().join("tmp"), &rom, Platform::Gba) {
        Err(e) => e,
        Ok(_) => panic!("a patch for another game was applied"),
    };
    assert!(err.0.contains("different version"), "{err}");
    assert!(!d.path().join("tmp").exists());
}

#[test]
fn no_patch_no_copy() {
    let d = tempfile::tempdir().unwrap();
    let rom = d.path().join("Game.gba");
    std::fs::write(&rom, SOURCE).unwrap();
    assert!(prepare_in(&d.path().join("tmp"), &rom, Platform::Gba)
        .unwrap()
        .is_none());
}

#[test]
fn discs_archives_and_big_games_are_not_patched() {
    let d = tempfile::tempdir().unwrap();
    let tmp = d.path().join("tmp");
    std::fs::write(d.path().join("Disc.ips"), b"junk").unwrap();
    std::fs::write(d.path().join("Disc.cue"), b"x").unwrap();
    assert!(
        prepare_in(&tmp, &d.path().join("Disc.cue"), Platform::PlayStation)
            .unwrap()
            .is_none()
    );
    assert!(prepare_in(&tmp, &d.path().join("Disc.cue"), Platform::Gba)
        .unwrap()
        .is_none());
    std::fs::write(d.path().join("Zip.ips"), b"junk").unwrap();
    std::fs::write(d.path().join("Zip.zip"), b"x").unwrap();
    assert!(prepare_in(&tmp, &d.path().join("Zip.zip"), Platform::Snes)
        .unwrap()
        .is_none());
    std::fs::write(d.path().join("Big.ips"), b"junk").unwrap();
    let big = std::fs::File::create(d.path().join("Big.z64")).unwrap();
    big.set_len(MAX_ROM + 1).unwrap();
    assert!(
        prepare_in(&tmp, &d.path().join("Big.z64"), Platform::Nintendo64)
            .unwrap()
            .is_none()
    );
}

#[test]
fn patch_files_are_not_games_on_the_shelf() {
    let d = tempfile::tempdir().unwrap();
    let dir = d.path().join("Games").join(Platform::Gba.dir_name());
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["Game.gba", "Game.ips", "Game.bps", "Game.ups"] {
        std::fs::write(dir.join(name), b"x").unwrap();
    }
    let carts = slot_store::scan(d.path()).unwrap();
    assert_eq!(carts.len(), 1);
    assert_eq!(carts[0].stem, "Game");
}
