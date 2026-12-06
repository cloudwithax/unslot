//! Global screenshots saved as PNGs into the card's `Pictures` folder (the Gallery app).

use std::path::{Path, PathBuf};

use slot_store::{atomic_write, format_stamp};

/// The Gallery app's directory on the card.
pub const DIR: &str = "Pictures";

/// Encodes top-down RGBA pixels as an opaque RGB PNG and saves it under `<root>/Pictures/`.
pub fn save_rgba(root: &Path, w: u32, h: u32, rgba: &[u8]) -> Result<PathBuf, String> {
    if w == 0 || h == 0 || rgba.len() < (w as usize * h as usize * 4) {
        return Err("empty framebuffer".into());
    }
    let dir = root.join(DIR);
    std::fs::create_dir_all(&dir).map_err(|e| format!("create Pictures: {e}"))?;
    let base = format!("Screenshot_{}.png", format_stamp(now_secs()));
    let dest = crate::apps::manage::free_name(&dir, &base);
    let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
    for px in rgba[..(w as usize * h as usize * 4)].chunks_exact(4) {
        rgb.extend_from_slice(&px[..3]);
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Rgb);
        enc.set_depth(png::BitDepth::Eight);
        let mut writer = enc.write_header().map_err(|e| format!("png header: {e}"))?;
        writer
            .write_image_data(&rgb)
            .map_err(|e| format!("png encode: {e}"))?;
    }
    atomic_write(&dest, &out).map_err(|e| format!("write screenshot: {e}"))?;
    Ok(dest)
}

fn now_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Captures the active Linux `/dev/fb0` page asynchronously (used while PortMaster ports own
/// the display outside of `slot`'s GL compositor).
pub fn capture_fb0(root: &Path) {
    #[cfg(target_os = "linux")]
    {
        let root = root.to_path_buf();
        let _ = std::thread::Builder::new()
            .name("slot-fb0-shot".into())
            .spawn(move || match read_fb0() {
                Ok((w, h, rgba)) => match save_rgba(&root, w, h, &rgba) {
                    Ok(path) => eprintln!("slot: screenshot saved {}", path.display()),
                    Err(e) => eprintln!("slot: screenshot failed: {e}"),
                },
                Err(e) => eprintln!("slot: fb0 screenshot failed: {e}"),
            });
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = root;
    }
}

#[cfg(target_os = "linux")]
fn read_fb0() -> Result<(u32, u32, Vec<u8>), String> {
    use std::io::{Read, Seek, SeekFrom};
    use std::os::unix::io::AsRawFd;

    #[repr(C)]
    #[derive(Default)]
    struct Bitfield {
        offset: u32,
        length: u32,
        msb_right: u32,
    }
    #[repr(C)]
    #[derive(Default)]
    struct VarInfo {
        xres: u32,
        yres: u32,
        xres_virtual: u32,
        yres_virtual: u32,
        xoffset: u32,
        yoffset: u32,
        bits_per_pixel: u32,
        grayscale: u32,
        red: Bitfield,
        green: Bitfield,
        blue: Bitfield,
        transp: Bitfield,
        rest: [u32; 20],
    }
    #[repr(C)]
    struct FixInfo {
        id: [u8; 16],
        smem_start: usize,
        smem_len: u32,
        kind: u32,
        type_aux: u32,
        visual: u32,
        xpanstep: u16,
        ypanstep: u16,
        ywrapstep: u16,
        line_length: u32,
        rest: [u8; 64],
    }

    const FBIOGET_VSCREENINFO: libc::c_ulong = 0x4600;
    const FBIOGET_FSCREENINFO: libc::c_ulong = 0x4602;

    let mut f = std::fs::File::open("/dev/fb0").map_err(|e| format!("open /dev/fb0: {e}"))?;
    let mut var = VarInfo::default();
    let mut fix = unsafe { std::mem::zeroed::<FixInfo>() };
    unsafe {
        if libc::ioctl(f.as_raw_fd(), FBIOGET_VSCREENINFO as _, &mut var) != 0 {
            return Err("FBIOGET_VSCREENINFO failed".into());
        }
        if libc::ioctl(f.as_raw_fd(), FBIOGET_FSCREENINFO as _, &mut fix) != 0 {
            return Err("FBIOGET_FSCREENINFO failed".into());
        }
    }
    let (w, h, bpp) = (var.xres, var.yres, var.bits_per_pixel);
    if w == 0 || h == 0 || (bpp != 32 && bpp != 16) {
        return Err(format!("unsupported fb0 mode {w}x{h}@{bpp}"));
    }
    let stride = fix.line_length as usize;
    let bpp_bytes = (bpp / 8) as usize;
    let start = var.yoffset as u64 * stride as u64;
    f.seek(SeekFrom::Start(start))
        .map_err(|e| format!("seek fb0: {e}"))?;
    let mut raw = vec![0u8; h as usize * stride];
    f.read_exact(&mut raw)
        .map_err(|e| format!("read fb0: {e}"))?;

    let mut rgba = vec![0u8; (w * h * 4) as usize];
    let xoff = var.xoffset as usize;
    for y in 0..h as usize {
        let row = &raw[y * stride..];
        for x in 0..w as usize {
            let at = (x + xoff) * bpp_bytes;
            let dst = (y * w as usize + x) * 4;
            if bpp == 32 {
                let p = u32::from_le_bytes([row[at], row[at + 1], row[at + 2], row[at + 3]]);
                rgba[dst] = ((p >> var.red.offset) & 0xff) as u8;
                rgba[dst + 1] = ((p >> var.green.offset) & 0xff) as u8;
                rgba[dst + 2] = ((p >> var.blue.offset) & 0xff) as u8;
                rgba[dst + 3] = 255;
            } else {
                let p = u16::from_le_bytes([row[at], row[at + 1]]) as u32;
                let scale = |off: u32, len: u32| -> u8 {
                    let mask = (1u32 << len.min(8)) - 1;
                    let v = (p >> off) & mask;
                    ((v * 255 + mask / 2) / mask.max(1)) as u8
                };
                rgba[dst] = scale(var.red.offset, var.red.length);
                rgba[dst + 1] = scale(var.green.offset, var.green.length);
                rgba[dst + 2] = scale(var.blue.offset, var.blue.length);
                rgba[dst + 3] = 255;
            }
        }
    }
    Ok((w, h, rgba))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_valid_png_into_pictures_and_avoids_overwriting() {
        let d = tempfile::tempdir().unwrap();
        let rgba = vec![
            0xff, 0x00, 0x00, 0xff, 0x00, 0xff, 0x00, 0xff, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff,
            0x00, 0xff,
        ];
        let a = save_rgba(d.path(), 2, 2, &rgba).unwrap();
        let b = save_rgba(d.path(), 2, 2, &rgba).unwrap();
        assert_ne!(a, b);
        assert_eq!(a.parent().unwrap(), d.path().join(DIR));
        let bytes = std::fs::read(&a).unwrap();
        assert!(bytes.starts_with(b"\x89PNG"));
        let (px, w, h) = slot_ui::decode_picture(&bytes).unwrap();
        assert_eq!((w, h), (2, 2));
        assert_eq!(&px[..4], &[0xff, 0x00, 0x00, 0xff]);
    }
}
