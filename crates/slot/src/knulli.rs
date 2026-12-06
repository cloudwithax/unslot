//! Save states from KNULLI, or any RetroArch, brought over with the game's saves: a
//! `<game>.state`, `.state1` to `.state9` or `.state.auto` put in `Saves/<Folder>` or
//! `States/<Folder>`, with the `.png` RetroArch keeps beside it. Each is taken once into the
//! states of the core the game plays on, the auto state as where it resumes if it has nowhere
//! yet, and the file is moved to `States/<Folder>/Imported`, so the next boot finds nothing.

use std::path::{Path, PathBuf};

use slot_store::{Core, Platform, StateRing};

const DONE_DIR: &str = "Imported";

pub fn import(root: &Path) {
    for platform in Platform::ALL {
        if matches!(platform, Platform::Ports | Platform::Apps) {
            continue;
        }
        for top in ["Saves", "States"] {
            let Ok(entries) = std::fs::read_dir(root.join(top).join(platform.dir_name())) else {
                continue;
            };
            for path in entries.flatten().map(|e| e.path()) {
                if let Some((stem, auto)) = name(&path).filter(|_| path.is_file()) {
                    import_one(root, platform, &path, &stem, auto);
                }
            }
        }
    }
}

/// The game a RetroArch state is of, and whether it is the auto state.
fn name(path: &Path) -> Option<(String, bool)> {
    let file = path.file_name()?.to_str()?;
    if let Some(stem) = file.strip_suffix(".state.auto") {
        return Some((stem.to_string(), true));
    }
    let (stem, slot) = file.rsplit_once(".state")?;
    (!stem.is_empty() && slot.bytes().all(|b| b.is_ascii_digit()))
        .then(|| (stem.to_string(), false))
}

fn import_one(root: &Path, platform: Platform, path: &Path, stem: &str, auto: bool) {
    let core = slot_store::core_for_platform(root, stem, platform);
    // These keep states of their own, not the core's.
    if matches!(core, Core::Drastic | Core::Ppsspp | Core::Pico8) {
        return;
    }
    let file = path.file_name().unwrap_or_default().to_string_lossy();
    let state = match std::fs::read(path).and_then(core_state) {
        Ok(state) => state,
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => {
            eprintln!("slot: import: {file} is not a state slot can read: {e}");
            put_away(root, platform, path);
            return;
        }
        Err(e) => return eprintln!("slot: import: {file}: {e}"),
    };
    let ring = StateRing::new(root, platform, core, stem);
    let resumes = auto && ring.read_resume().ok().flatten().is_none();
    let put = match resumes {
        true => ring.write_resume(&state),
        false => {
            let thumb = std::fs::read(thumb_of(path)).ok();
            ring.insert(&state, thumb.as_deref(), modified(path))
        }
    };
    match put {
        Ok(()) => {
            let into = if resumes { "resume point" } else { "states" };
            eprintln!(
                "slot: import: {file} is now {stem}'s {into} on {}",
                core.as_str()
            );
            put_away(root, platform, path);
        }
        Err(e) => eprintln!("slot: import: {file}: {e}"),
    }
}

/// The core's own state out of what RetroArch wrote: unpacked if it compressed it, and out of
/// the RASTATE wrapping RetroArch 1.17 and on put round it.
fn core_state(bytes: Vec<u8>) -> std::io::Result<Vec<u8>> {
    let bytes = match bytes.starts_with(crate::persist::RZIP_MAGIC) {
        true => crate::persist::unrzip(&bytes)?,
        false => bytes,
    };
    let Some(rest) = bytes.strip_prefix(b"RASTATE") else {
        return Ok(bytes);
    };
    let bad = || std::io::Error::new(std::io::ErrorKind::InvalidData, "bad RASTATE");
    // A version byte, then blocks of a four letter name, a length, and what is in it padded to 8.
    let mut rest = rest.get(1..).ok_or_else(bad)?;
    while let Some((head, body)) = rest.split_first_chunk::<8>() {
        let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]) as usize;
        match &head[..4] {
            b"MEM " => return body.get(..len).map(<[u8]>::to_vec).ok_or_else(bad),
            b"END " => break,
            _ => rest = body.get(len.next_multiple_of(8)..).ok_or_else(bad)?,
        }
    }
    Err(bad())
}

fn thumb_of(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".png");
    name.into()
}

fn modified(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}

/// Moves a state, and its picture, where the next boot will not look.
fn put_away(root: &Path, platform: Platform, path: &Path) {
    let done = root.join("States").join(platform.dir_name()).join(DONE_DIR);
    if let Err(e) = std::fs::create_dir_all(&done) {
        return eprintln!("slot: import: {}: {e}", done.display());
    }
    for from in [thumb_of(path), path.to_path_buf()] {
        let Some(name) = from.file_name() else {
            continue;
        };
        match std::fs::rename(&from, done.join(name)) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                eprintln!("slot: import: could not move {}: {e}", from.display())
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rastate(mem: &[u8]) -> Vec<u8> {
        let mut out = b"RASTATE\x01".to_vec();
        for (id, body) in [
            (b"ACHV", &b"cheevo"[..]),
            (b"MEM ", mem),
            (b"END ", &[][..]),
        ] {
            out.extend_from_slice(id);
            out.extend_from_slice(&(body.len() as u32).to_le_bytes());
            out.extend_from_slice(body);
            out.resize(out.len().next_multiple_of(8), 0);
        }
        out
    }

    fn rzip(bytes: &[u8]) -> Vec<u8> {
        let mut out = crate::persist::RZIP_MAGIC.to_vec();
        out.extend_from_slice(&4u32.to_le_bytes());
        out.extend_from_slice(&(bytes.len() as u64).to_le_bytes());
        for chunk in bytes.chunks(4) {
            let z = miniz_oxide::deflate::compress_to_vec_zlib(chunk, 6);
            out.extend_from_slice(&(z.len() as u32).to_le_bytes());
            out.extend_from_slice(&z);
        }
        out
    }

    fn core(root: &Path, stem: &str) -> Core {
        slot_store::core_for_platform(root, stem, Platform::Gba)
    }

    #[test]
    fn retroarch_state_names_say_the_game_and_whether_it_is_the_auto_one() {
        let n = |s: &str| name(Path::new(s));
        assert_eq!(
            n("Metroid (USA).state"),
            Some(("Metroid (USA)".into(), false))
        );
        assert_eq!(
            n("Metroid (USA).state7"),
            Some(("Metroid (USA)".into(), false))
        );
        assert_eq!(
            n("Metroid (USA).state.auto"),
            Some(("Metroid (USA)".into(), true))
        );
        assert_eq!(n("Metroid (USA).state1.png"), None);
        assert_eq!(n("Metroid (USA).srm"), None);
        assert_eq!(n("Metroid (USA).statement"), None);
    }

    #[test]
    fn the_core_state_comes_out_of_compression_and_the_rastate_wrapping() {
        let mem = b"core state bytes".to_vec();
        assert_eq!(core_state(mem.clone()).unwrap(), mem);
        assert_eq!(core_state(rastate(&mem)).unwrap(), mem);
        assert_eq!(core_state(rzip(&rastate(&mem))).unwrap(), mem);
        let cut = rastate(&mem)[..20].to_vec();
        assert_eq!(
            core_state(cut).unwrap_err().kind(),
            std::io::ErrorKind::InvalidData
        );
    }

    #[test]
    fn knulli_states_are_taken_once_and_put_away() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        crate::root::ensure(root);
        let saves = root.join("Saves/GBA");
        let states = root.join("States/GBA");
        std::fs::write(saves.join("Zelda.state1"), rzip(&rastate(b"slot one"))).unwrap();
        std::fs::write(saves.join("Zelda.state1.png"), b"png").unwrap();
        std::fs::write(states.join("Zelda.state.auto"), b"auto").unwrap();
        std::fs::write(saves.join("Zelda.srm"), b"save").unwrap();

        import(root);

        let ring = StateRing::new(root, Platform::Gba, core(root, "Zelda"), "Zelda");
        assert_eq!(ring.read_resume().unwrap().unwrap(), b"auto");
        let list = ring.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(
            ring.read(&list[0].stamp).unwrap(),
            (b"slot one".to_vec(), b"png".to_vec())
        );
        let done = states.join(DONE_DIR);
        for f in ["Zelda.state1", "Zelda.state1.png", "Zelda.state.auto"] {
            assert!(done.join(f).is_file(), "{f} put away");
        }
        assert!(saves.join("Zelda.srm").is_file());
        assert!(!saves.join("Zelda.state1").exists());

        import(root);
        assert_eq!(ring.list().unwrap().len(), 1);
    }

    #[test]
    fn an_auto_state_never_takes_the_place_of_a_resume_already_there() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        crate::root::ensure(root);
        let ring = StateRing::new(root, Platform::Gba, core(root, "Zelda"), "Zelda");
        ring.write_resume(b"mine").unwrap();
        std::fs::write(root.join("Saves/GBA/Zelda.state.auto"), b"auto").unwrap();

        import(root);

        assert_eq!(ring.read_resume().unwrap().unwrap(), b"mine");
        let list = ring.list().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(ring.read(&list[0].stamp).unwrap().0, b"auto");
    }

    #[test]
    fn a_file_that_is_not_a_state_is_put_away_not_read_every_boot() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        crate::root::ensure(root);
        std::fs::write(
            root.join("Saves/GBA/Zelda.state2"),
            b"RASTATE\x01MEM \xff\0\0\0",
        )
        .unwrap();

        import(root);

        let ring = StateRing::new(root, Platform::Gba, core(root, "Zelda"), "Zelda");
        assert!(ring.list().unwrap().is_empty());
        assert!(root.join("States/GBA/Imported/Zelda.state2").is_file());
    }
}
