use std::path::Path;

pub fn cover(path: &Path, w: u32, h: u32) -> Option<Vec<u8>> {
    let (src, sw, sh) = decode(path)?;
    cover_rgba(&src, sw, sh, w, h)
}

pub fn cover_bytes(bytes: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let (src, sw, sh) = decode_bytes(bytes)?;
    cover_rgba(&src, sw, sh, w, h)
}

/// Below this a pixel of a cutout counts as clear: renders carry a faint fringe.
const CLEAR_BELOW: u8 = 16;

/// The picture's visible part fitted whole inside `w` by `h`, centred across and standing on the
/// bottom, clear round it. Averaged premultiplied, so a cutout's clear ground does not darken
/// its rim.
pub fn contain(path: &Path, w: u32, h: u32) -> Option<Vec<u8>> {
    let (src, sw, sh) = decode(path)?;
    let seen = |x: u32, y: u32| src[((y * sw + x) * 4 + 3) as usize] >= CLEAR_BELOW;
    let mut xs = (0..sw).filter(|&x| (0..sh).any(|y| seen(x, y)));
    let (x0, x1) = (xs.clone().next()?, xs.next_back()? + 1);
    let mut ys = (0..sh).filter(|&y| (x0..x1).any(|x| seen(x, y)));
    let (y0, y1) = (ys.clone().next()?, ys.next_back()? + 1);
    let (cw, ch) = (x1 - x0, y1 - y0);
    let mut cut = Vec::with_capacity((cw * ch * 4) as usize);
    for y in y0..y1 {
        for px in src[((y * sw + x0) * 4) as usize..((y * sw + x1) * 4) as usize].chunks_exact(4) {
            let a = u32::from(px[3]);
            cut.extend((0..3).map(|c| ((u32::from(px[c]) * a + 127) / 255) as u8));
            cut.push(px[3]);
        }
    }
    let scale = (w as f32 / cw as f32).min(h as f32 / ch as f32);
    let fw = ((cw as f32 * scale).round() as u32).clamp(1, w);
    let fh = ((ch as f32 * scale).round() as u32).clamp(1, h);
    let fitted = cover_rgba(&cut, cw, ch, fw, fh)?;
    let (ox, oy) = ((w - fw) / 2, h - fh);
    let mut out = vec![0u8; (w * h * 4) as usize];
    for (i, px) in fitted.chunks_exact(4).enumerate() {
        let (x, y) = (i as u32 % fw, i as u32 / fw);
        let a = u32::from(px[3]);
        let at = (((oy + y) * w + ox + x) * 4) as usize;
        for c in 0..3 {
            out[at + c] = (u32::from(px[c]) * 255 + a / 2)
                .checked_div(a)
                .unwrap_or(0)
                .min(255) as u8;
        }
        out[at + 3] = px[3];
    }
    Some(out)
}

/// Whether a picture is a cutout rather than an opaque rectangle (a scan or photo with its ground
/// left in). ScreenScraper `support-2D` cartridge renders are often cropped tightly to the flat
/// sides of the shell, leaving only rounded/notched corners or tapered edges transparent.
pub fn is_cutout(bytes: &[u8]) -> bool {
    let Some((px, w, h)) = decode_bytes(bytes) else {
        return false;
    };
    if w < 2 || h < 2 {
        return false;
    }
    let is_clear = |x: u32, y: u32| px[((y * w + x) * 4 + 3) as usize] < CLEAR_BELOW;
    let clear_corners = [(0, 0), (w - 1, 0), (0, h - 1), (w - 1, h - 1)]
        .into_iter()
        .filter(|&(x, y)| is_clear(x, y))
        .count();
    if clear_corners >= 2 {
        return true;
    }
    let edge = (0..w)
        .flat_map(|x| [(x, 0), (x, h - 1)])
        .chain((1..h - 1).flat_map(|y| [(0, y), (w - 1, y)]));
    let (mut clear, mut all) = (0usize, 0usize);
    for (x, y) in edge {
        all += 1;
        clear += usize::from(is_clear(x, y));
    }
    clear * 20 >= all
}

pub(crate) fn cover_rgba(src: &[u8], sw: u32, sh: u32, w: u32, h: u32) -> Option<Vec<u8>> {
    if sw == 0 || sh == 0 {
        return None;
    }

    let scale = (w as f32 / sw as f32).max(h as f32 / sh as f32);
    let ox = (sw as f32 - w as f32 / scale) / 2.0;
    let oy = (sh as f32 - h as f32 / scale) / 2.0;

    let mut out = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let y0 = oy + y as f32 / scale;
        let y1 = oy + (y + 1) as f32 / scale;
        for x in 0..w {
            let x0 = ox + x as f32 / scale;
            let x1 = ox + (x + 1) as f32 / scale;
            let px = box_average(src, sw, sh, x0, y0, x1, y1);
            out[((y * w + x) * 4) as usize..][..4].copy_from_slice(&px);
        }
    }
    Some(out)
}

fn box_average(src: &[u8], sw: u32, sh: u32, x0: f32, y0: f32, x1: f32, y1: f32) -> [u8; 4] {
    let xa = (x0.floor().max(0.0) as u32).min(sw - 1);
    let ya = (y0.floor().max(0.0) as u32).min(sh - 1);
    let xb = ((x1.ceil() as u32).max(xa + 1)).min(sw);
    let yb = ((y1.ceil() as u32).max(ya + 1)).min(sh);

    let mut acc = [0u32; 4];
    let mut n = 0u32;
    for y in ya..yb {
        for x in xa..xb {
            let i = ((y * sw + x) * 4) as usize;
            for c in 0..4 {
                acc[c] += src[i + c] as u32;
            }
            n += 1;
        }
    }
    let mut out = [0u8; 4];
    for c in 0..4 {
        out[c] = ((acc[c] + n / 2) / n) as u8;
    }
    out
}

/// `src` fitted whole inside `w` by `h`, keeping its shape: the scaled picture and its size.
pub(crate) fn fit_rgba(
    src: &[u8],
    sw: u32,
    sh: u32,
    w: u32,
    h: u32,
) -> Option<(Vec<u8>, u32, u32)> {
    if sw == 0 || sh == 0 {
        return None;
    }
    let scale = (w as f32 / sw as f32).min(h as f32 / sh as f32);
    let fw = ((sw as f32 * scale).round() as u32).clamp(1, w);
    let fh = ((sh as f32 * scale).round() as u32).clamp(1, h);
    Some((cover_rgba(src, sw, sh, fw, fh)?, fw, fh))
}

/// A PNG's width and height, from its header alone.
pub fn png_size(path: &Path) -> Option<(u32, u32)> {
    let mut head = [0u8; 24];
    std::io::Read::read_exact(&mut std::fs::File::open(path).ok()?, &mut head).ok()?;
    if !head.starts_with(b"\x89PNG") || &head[12..16] != b"IHDR" {
        return None;
    }
    let be = |at: usize| u32::from_be_bytes([head[at], head[at + 1], head[at + 2], head[at + 3]]);
    let (w, h) = (be(16), be(20));
    (w > 0 && h > 0).then_some((w, h))
}

fn decode(path: &Path) -> Option<(Vec<u8>, u32, u32)> {
    let bytes = std::fs::read(path).ok()?;
    decode_bytes(&bytes)
}

/// A picture on the card decoded no larger than it need be to fill `w` by `h`: a JPEG is
/// decoded at a half, a quarter or an eighth of its size where that is still enough, which is
/// what makes a camera's photos quick to show.
pub(crate) fn decode_near(path: &Path, w: u32, h: u32) -> Option<(Vec<u8>, u32, u32)> {
    let bytes = std::fs::read(path).ok()?;
    match bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        true => decode_jpeg_at(&bytes, Some((w, h))),
        false => decode_png(&bytes),
    }
}

/// A PNG or a JPEG, told apart by its first bytes rather than its name.
pub fn decode_bytes(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    match bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        true => decode_jpeg_bytes(bytes),
        false => decode_png(bytes),
    }
}

/// A JPEG as RGBA, as most wallpapers come. Bounded like a PNG: a picture past 16 million pixels
/// is refused rather than held.
fn decode_jpeg_bytes(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    decode_jpeg_at(bytes, None)
}

fn decode_jpeg_at(bytes: &[u8], near: Option<(u32, u32)>) -> Option<(Vec<u8>, u32, u32)> {
    let mut dec = jpeg_decoder::Decoder::new(bytes);
    dec.read_info().ok()?;
    if let Some((w, h)) = near {
        let fit = |n: u32| n.clamp(1, u32::from(u16::MAX)) as u16;
        dec.scale(fit(w), fit(h)).ok()?;
    }
    let info = dec.info()?;
    let (w, h) = (u32::from(info.width), u32::from(info.height));
    if w == 0 || h == 0 || w as u64 * h as u64 > 16 << 20 {
        return None;
    }
    let px = dec.decode().ok()?;
    let rgba: Vec<u8> = match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => px
            .chunks_exact(3)
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        jpeg_decoder::PixelFormat::L8 => px.iter().flat_map(|&l| [l, l, l, 255]).collect(),
        jpeg_decoder::PixelFormat::L16 => px
            .chunks_exact(2)
            .flat_map(|p| [p[0], p[0], p[0], 255])
            .collect(),
        jpeg_decoder::PixelFormat::CMYK32 => px
            .chunks_exact(4)
            .flat_map(|p| {
                let k = 255 - p[3] as u32;
                let ch = |c: u8| ((255 - c as u32) * k / 255) as u8;
                [ch(p[0]), ch(p[1]), ch(p[2]), 255]
            })
            .collect(),
    };
    if rgba.len() == (w * h * 4) as usize {
        Some((rgba, w, h))
    } else {
        None
    }
}

pub(crate) fn decode_png(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    let orientation = exif_chunk(bytes).and_then(exif_orientation).unwrap_or(1);
    let mut dec = png::Decoder::new(bytes);
    dec.set_transformations(png::Transformations::normalize_to_color8());
    dec.set_limits(png::Limits { bytes: 64 << 20 });

    let mut reader = dec.read_info().ok()?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buf).ok()?;
    let src = &buf[..info.buffer_size()];
    let n = (info.width * info.height) as usize;

    let mut rgba = vec![255u8; n * 4];
    match info.color_type {
        png::ColorType::Rgba => rgba.copy_from_slice(src),
        png::ColorType::Rgb => {
            for i in 0..n {
                rgba[i * 4..i * 4 + 3].copy_from_slice(&src[i * 3..i * 3 + 3]);
            }
        }
        png::ColorType::Grayscale => {
            for i in 0..n {
                rgba[i * 4..i * 4 + 3].fill(src[i]);
            }
        }
        png::ColorType::GrayscaleAlpha => {
            for i in 0..n {
                rgba[i * 4..i * 4 + 3].fill(src[i * 2]);
                rgba[i * 4 + 3] = src[i * 2 + 1];
            }
        }
        png::ColorType::Indexed => return None,
    }
    Some(orient(rgba, info.width, info.height, orientation))
}

fn exif_chunk(png: &[u8]) -> Option<&[u8]> {
    let mut at = 8;
    loop {
        let len = u32::from_be_bytes(png.get(at..at + 4)?.try_into().ok()?) as usize;
        let kind = png.get(at + 4..at + 8)?;
        match kind {
            b"eXIf" => return png.get(at + 8..at + 8 + len),
            b"IDAT" | b"IEND" => return None,
            _ => at += 12 + len,
        }
    }
}

fn exif_orientation(exif: &[u8]) -> Option<u16> {
    let big = match exif.get(..2)? {
        b"MM" => true,
        b"II" => false,
        _ => return None,
    };
    let u16_at = |i: usize| {
        let b: [u8; 2] = exif.get(i..i + 2)?.try_into().ok()?;
        Some(if big {
            u16::from_be_bytes(b)
        } else {
            u16::from_le_bytes(b)
        })
    };
    let u32_at = |i: usize| {
        let b: [u8; 4] = exif.get(i..i + 4)?.try_into().ok()?;
        Some(if big {
            u32::from_be_bytes(b)
        } else {
            u32::from_le_bytes(b)
        })
    };
    let ifd = u32_at(4)? as usize;
    let count = u16_at(ifd)? as usize;
    (0..count)
        .map(|n| ifd + 2 + n * 12)
        .find(|&e| u16_at(e) == Some(0x0112))
        .and_then(|e| u16_at(e + 8))
}

fn orient(src: Vec<u8>, w: u32, h: u32, orientation: u16) -> (Vec<u8>, u32, u32) {
    if !(2..=8).contains(&orientation) {
        return (src, w, h);
    }
    let (dw, dh) = if orientation >= 5 { (h, w) } else { (w, h) };
    let mut out = vec![0u8; src.len()];
    for y in 0..dh {
        for x in 0..dw {
            let (sx, sy) = match orientation {
                2 => (w - 1 - x, y),
                3 => (w - 1 - x, h - 1 - y),
                4 => (x, h - 1 - y),
                5 => (y, x),
                6 => (y, h - 1 - x),
                7 => (w - 1 - y, h - 1 - x),
                _ => (w - 1 - y, x),
            };
            let s = ((sy * w + sx) * 4) as usize;
            let d = ((y * dw + x) * 4) as usize;
            out[d..d + 4].copy_from_slice(&src[s..s + 4]);
        }
    }
    (out, dw, dh)
}

pub(crate) fn render_svg(svg: &str, w: u32, h: u32) -> Option<Vec<u8>> {
    let tree = usvg::Tree::from_str(svg, &usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(w, h)?;
    let size = tree.size();
    let scale =
        resvg::tiny_skia::Transform::from_scale(w as f32 / size.width(), h as f32 / size.height());
    resvg::render(&tree, scale, &mut pixmap.as_mut());
    let mut rgba = pixmap.data().to_vec();
    unpremultiply(&mut rgba);
    Some(rgba)
}

fn unpremultiply(rgba: &mut [u8]) {
    for px in rgba.chunks_exact_mut(4) {
        let a = px[3];
        if a == 0 || a == 255 {
            continue;
        }
        for c in &mut px[..3] {
            *c = ((*c as u32 * 255 + a as u32 / 2) / a as u32).min(255) as u8;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_jpeg_covers_like_a_png() {
        // Red over blue, 16 by 16.
        let bytes = include_bytes!("../tests/fixtures/two-bands.jpg");
        let px = cover_bytes(bytes, 4, 4).expect("the jpeg did not decode");
        let (top, bottom) = (&px[..4], &px[(3 * 4 * 4)..][..4]);
        assert!(top[0] > 180 && top[2] < 80, "the top is not red: {top:?}");
        assert!(
            bottom[2] > 180 && bottom[0] < 80,
            "the bottom is not blue: {bottom:?}"
        );
        assert_eq!(top[3], 255);
    }

    #[test]
    fn a_greyscale_jpeg_is_grey() {
        let px = cover_bytes(include_bytes!("../tests/fixtures/grey.jpg"), 2, 2).unwrap();
        let p = &px[..4];
        assert!(
            p[0] == p[1] && p[1] == p[2] && (120..=136).contains(&p[0]),
            "{p:?}"
        );
    }

    #[test]
    fn a_broken_jpeg_is_nothing() {
        let mut bytes = include_bytes!("../tests/fixtures/two-bands.jpg").to_vec();
        bytes.truncate(40);
        assert!(cover_bytes(&bytes, 4, 4).is_none());
    }
}
