//! Soft-patching: a romhack or fan translation that sits beside its game as `<game>.ips`, `.bps`
//! or `.ups`, as RetroArch looks for them, is applied to the game in memory as it loads. The game
//! file on the card is never touched, and saves and states stay named for it.

use std::path::{Path, PathBuf};

use slot_store::Platform;

/// The patch extensions, in the order one is chosen when several sit beside the game.
const EXTENSIONS: [&str; 3] = ["bps", "ups", "ips"];

/// The biggest game that is patched: a cartridge's, not a disc's. The patched copy lives in
/// memory-backed `/tmp` on the handhelds while the core reads it.
pub const MAX_ROM: u64 = 64 * 1024 * 1024;

/// Whether a file is a patch, so the shelf, search and sync do not take it for a game.
pub fn is_patch(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// The patch beside `rom` with the same name, if there is one.
pub fn find(rom: &Path) -> Option<PathBuf> {
    let stem = rom.file_stem()?;
    let dir = rom.parent()?;
    let names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .collect();
    EXTENSIONS.iter().find_map(|ext| {
        let want = format!("{}.{ext}", stem.to_string_lossy());
        names
            .iter()
            .find(|n| n.eq_ignore_ascii_case(&want))
            .map(|n| dir.join(n))
    })
}

/// Why a patch was not applied, short enough for the alert a game that will not start shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PatchError(pub String);

impl std::fmt::Display for PatchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn bad(why: &str) -> PatchError {
    PatchError(why.into())
}

/// `rom` with `patch` applied, whichever of IPS, BPS or UPS the patch is by its first bytes.
pub fn apply(patch: &[u8], rom: &[u8]) -> Result<Vec<u8>, PatchError> {
    match patch {
        p if p.starts_with(b"PATCH") => ips(p, rom),
        p if p.starts_with(b"BPS1") => bps(p, rom),
        p if p.starts_with(b"UPS1") => ups(p, rom),
        _ => Err(bad("The patch is not an IPS, BPS or UPS file")),
    }
}

fn crc(bytes: &[u8]) -> u32 {
    crc32fast::hash(bytes)
}

fn tail_crcs(patch: &[u8]) -> Result<(u32, u32, u32), PatchError> {
    let tail = patch
        .len()
        .checked_sub(12)
        .and_then(|at| patch.get(at..))
        .ok_or_else(|| bad("The patch is cut short"))?;
    let word = |i: usize| u32::from_le_bytes([tail[i], tail[i + 1], tail[i + 2], tail[i + 3]]);
    Ok((word(0), word(4), word(8)))
}

/// Checks the patch's own sum and the game's against what the patch was made for.
fn verify(patch: &[u8], rom: &[u8]) -> Result<u32, PatchError> {
    let (source, target, own) = tail_crcs(patch)?;
    if crc(&patch[..patch.len() - 4]) != own {
        return Err(bad("The patch file is damaged"));
    }
    if crc(rom) != source {
        return Err(bad("This patch is for a different version of the game"));
    }
    Ok(target)
}

fn check_target(out: &[u8], target: u32) -> Result<(), PatchError> {
    match crc(out) == target {
        true => Ok(()),
        false => Err(bad("The patched game did not come out right")),
    }
}

/// A number as BPS and UPS write them: seven bits a byte, low first, the last byte's top bit set.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> Result<u8, PatchError> {
        let b = *self
            .bytes
            .get(self.at)
            .ok_or_else(|| bad("The patch is cut short"))?;
        self.at += 1;
        Ok(b)
    }

    fn number(&mut self) -> Result<u64, PatchError> {
        let (mut data, mut shift) = (0u64, 1u64);
        loop {
            let x = self.byte()?;
            data = data
                .checked_add(
                    u64::from(x & 0x7f)
                        .checked_mul(shift)
                        .ok_or_else(|| bad("The patch is damaged"))?,
                )
                .ok_or_else(|| bad("The patch is damaged"))?;
            if x & 0x80 != 0 {
                return Ok(data);
            }
            shift = shift
                .checked_shl(7)
                .ok_or_else(|| bad("The patch is damaged"))?;
            data = data
                .checked_add(shift)
                .ok_or_else(|| bad("The patch is damaged"))?;
        }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], PatchError> {
        let end = self
            .at
            .checked_add(n)
            .ok_or_else(|| bad("The patch is damaged"))?;
        let out = self
            .bytes
            .get(self.at..end)
            .ok_or_else(|| bad("The patch is cut short"))?;
        self.at = end;
        Ok(out)
    }
}

/// A patched game's size is capped as the game is, so a damaged patch cannot ask for the moon.
fn size_of(n: u64) -> Result<usize, PatchError> {
    match n <= MAX_ROM {
        true => Ok(n as usize),
        false => Err(bad("The patched game would be too big")),
    }
}

fn ips(patch: &[u8], rom: &[u8]) -> Result<Vec<u8>, PatchError> {
    let mut out = rom.to_vec();
    let mut r = Reader {
        bytes: patch,
        at: 5,
    };
    let grow = |out: &mut Vec<u8>, to: usize| -> Result<(), PatchError> {
        size_of(to as u64)?;
        if out.len() < to {
            out.resize(to, 0);
        }
        Ok(())
    };
    loop {
        let head = r.take(3)?;
        if head == b"EOF" {
            break;
        }
        let offset =
            (usize::from(head[0]) << 16) | (usize::from(head[1]) << 8) | usize::from(head[2]);
        let size = r.take(2)?;
        let size = (usize::from(size[0]) << 8) | usize::from(size[1]);
        match size {
            // A run of one byte.
            0 => {
                let run = r.take(2)?;
                let run = (usize::from(run[0]) << 8) | usize::from(run[1]);
                let value = r.byte()?;
                grow(&mut out, offset + run)?;
                out[offset..offset + run].fill(value);
            }
            _ => {
                let data = r.take(size)?;
                grow(&mut out, offset + size)?;
                out[offset..offset + size].copy_from_slice(data);
            }
        }
    }
    // Some tools end the patch with the length the game is cut to.
    if let Ok(len) = r.take(3) {
        let len = (usize::from(len[0]) << 16) | (usize::from(len[1]) << 8) | usize::from(len[2]);
        out.truncate(len);
    }
    Ok(out)
}

fn ups(patch: &[u8], rom: &[u8]) -> Result<Vec<u8>, PatchError> {
    let target = verify(patch, rom)?;
    let body = &patch[..patch.len() - 12];
    let mut r = Reader { bytes: body, at: 4 };
    let (from, to) = (r.number()?, r.number()?);
    if from != rom.len() as u64 {
        return Err(bad("This patch is for a different version of the game"));
    }
    let mut out = rom.to_vec();
    out.resize(size_of(to)?, 0);
    let mut at = 0usize;
    while r.at < body.len() {
        at = at
            .checked_add(r.number()? as usize)
            .ok_or_else(|| bad("The patch is damaged"))?;
        loop {
            let x = r.byte()?;
            if let Some(b) = out.get_mut(at) {
                *b ^= x;
            }
            at += 1;
            if x == 0 {
                break;
            }
        }
    }
    check_target(&out, target)?;
    Ok(out)
}

fn bps(patch: &[u8], rom: &[u8]) -> Result<Vec<u8>, PatchError> {
    let target = verify(patch, rom)?;
    let body = &patch[..patch.len() - 12];
    let mut r = Reader { bytes: body, at: 4 };
    let (from, to, meta) = (r.number()?, r.number()?, r.number()?);
    if from != rom.len() as u64 {
        return Err(bad("This patch is for a different version of the game"));
    }
    r.take(usize::try_from(meta).map_err(|_| bad("The patch is damaged"))?)?;
    let to = size_of(to)?;
    let mut out: Vec<u8> = Vec::with_capacity(to);
    let (mut source_at, mut target_at) = (0i64, 0i64);
    while r.at < body.len() {
        let word = r.number()?;
        let len = (word >> 2) as usize + 1;
        if out.len() + len > to {
            return Err(bad("The patch is damaged"));
        }
        match word & 3 {
            0 => {
                let from = out.len();
                let src = rom
                    .get(from..from + len)
                    .ok_or_else(|| bad("The patch is damaged"))?;
                out.extend_from_slice(src);
            }
            1 => out.extend_from_slice(r.take(len)?),
            kind => {
                let off = r.number()?;
                let delta = match off & 1 {
                    0 => (off >> 1) as i64,
                    _ => -((off >> 1) as i64),
                };
                // The copy walks on from its offset a byte at a time, since a copy from the
                // game's own output may overlap what it is writing.
                let cursor = if kind == 2 {
                    &mut source_at
                } else {
                    &mut target_at
                };
                *cursor += delta;
                for _ in 0..len {
                    let at = usize::try_from(*cursor).map_err(|_| bad("The patch is damaged"))?;
                    let b = match kind {
                        2 => *rom.get(at).ok_or_else(|| bad("The patch is damaged"))?,
                        _ => *out.get(at).ok_or_else(|| bad("The patch is damaged"))?,
                    };
                    out.push(b);
                    *cursor += 1;
                }
            }
        }
    }
    if out.len() != to {
        return Err(bad("The patch is damaged"));
    }
    check_target(&out, target)?;
    Ok(out)
}

/// A patched copy of a game in a folder of its own, taken away when this is dropped. It keeps
/// the game's file name, so the core sees the same extension.
pub struct Patched {
    dir: PathBuf,
    pub path: PathBuf,
}

impl Drop for Patched {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// Systems whose games are not one cartridge-sized file, or that no libretro core here loads
/// from the shelf's path: discs, arcade sets, computers' disks, ports and apps.
fn skips(platform: Platform) -> bool {
    use Platform::*;
    matches!(
        platform,
        PlayStation
            | SegaCd
            | PcEngineCd
            | Dreamcast
            | NeoGeoCd
            | PcFx
            | Psp
            | Nds
            | Arcade
            | Cps1
            | Cps2
            | Cps3
            | NeoGeo
            | Ports
            | Apps
            | Pico8
            | Tic80
            | ScummVm
            | Dos
            | Pc98
            | X68000
            | Amiga
            | AtariSt
            | Atari800
            | Commodore64
            | ZxSpectrum
            | AmstradCpc
    )
}

/// What a game loads from: the patched copy of it when a patch sits beside it, or None when
/// none does or the game is not one that is patched. An error says in a few words why a patch
/// that is there could not be used, so the game is not started broken.
pub fn prepare(rom: &Path, platform: Platform) -> Result<Option<Patched>, PatchError> {
    prepare_in(&std::env::temp_dir().join("unslot-patched"), rom, platform)
}

pub fn prepare_in(
    base: &Path,
    rom: &Path,
    platform: Platform,
) -> Result<Option<Patched>, PatchError> {
    if skips(platform) {
        return Ok(None);
    }
    let Some(patch_file) = find(rom) else {
        return Ok(None);
    };
    let ext = rom.extension().and_then(|e| e.to_str()).unwrap_or_default();
    if [
        "zip", "7z", "m3u", "cue", "chd", "iso", "gdi", "cdi", "ccd", "toc", "cso", "pbp",
    ]
    .iter()
    .any(|x| ext.eq_ignore_ascii_case(x))
    {
        return Ok(None);
    }
    let size = std::fs::metadata(rom)
        .map_err(|e| bad(&format!("The game could not be read: {e}")))?
        .len();
    if size > MAX_ROM {
        eprintln!(
            "slot: patch: {} is too big to patch, started as it is",
            rom.display()
        );
        return Ok(None);
    }
    let read = |p: &Path| std::fs::read(p).map_err(|e| bad(&format!("{}: {e}", p.display())));
    let (patch, original) = (read(&patch_file)?, read(rom)?);
    let patched = apply(&patch, &original).map_err(|e| {
        eprintln!("slot: patch: {}: {e}", patch_file.display());
        e
    })?;
    let name = rom.file_name().ok_or_else(|| bad("The game has no name"))?;
    // A run that went down may have left its copy behind.
    let _ = std::fs::remove_dir_all(base);
    std::fs::create_dir_all(base).map_err(|e| bad(&format!("No room to patch the game: {e}")))?;
    let path = base.join(name);
    if let Err(e) = std::fs::write(&path, &patched) {
        let _ = std::fs::remove_dir_all(base);
        return Err(bad(&format!("No room to patch the game: {e}")));
    }
    eprintln!(
        "slot: patch: {} applied to {}, {} bytes",
        patch_file.display(),
        rom.display(),
        patched.len()
    );
    Ok(Some(Patched {
        dir: base.to_path_buf(),
        path,
    }))
}
