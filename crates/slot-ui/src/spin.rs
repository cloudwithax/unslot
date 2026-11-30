//! A UMD spins its disc behind its caddy's window as it seats. The slot cannot turn the whole
//! face as it does a bare disc, or the caddy would spin too, so the face is split in two: the
//! disc, cut round from the window, which turns, and the caddy with the window cut out of it,
//! drawn still over the disc. Unturned, the two make up the face they were cut from.

use slot_store::Cart;

use crate::board::{padded, TURN_PAD};
use crate::cart::{render_of, CartFace};
use crate::media::Media;

/// A medium's face split for its spin.
pub struct SpinFaces {
    /// The window's disc, padded by `TURN_PAD` so its rim stays smooth as it turns.
    pub disc: CartFace,
    /// The face with the window cut out.
    pub shell: CartFace,
}

/// How far inside the disc's rim the cut in the shell stops, in the shell's pixels: the rim
/// stays under the plastic, so no gap opens round the disc as it turns.
const LAP: f32 = 1.5;

/// The disc and shell of `face`, the face built for `cart`, when its medium turns a disc behind
/// a window. A picture of the real one is drawn whole, its window wherever the photo put it.
pub fn spin_faces(cart: &Cart, face: &CartFace) -> Option<SpinFaces> {
    let media = Media::of(cart.platform)?;
    let (wx, wy, ww, wh) = media.window()?;
    if (face.w, face.h) != media.size() || render_of(cart).is_some() {
        return None;
    }
    let radius = ww as f32 / 2.0;
    let mut disc = CartFace {
        rgba: Vec::with_capacity((ww * wh * 4) as usize),
        w: ww,
        h: wh,
    };
    let mut shell = CartFace {
        rgba: face.rgba.clone(),
        w: face.w,
        h: face.h,
    };
    for y in 0..wh {
        for x in 0..ww {
            let r = (x as f32 + 0.5 - radius).hypot(y as f32 + 0.5 - wh as f32 / 2.0);
            let at = (((wy + y) * face.w + wx + x) * 4) as usize;
            let px = &face.rgba[at..at + 4];
            let cover = (radius - r + 0.5).clamp(0.0, 1.0);
            disc.rgba
                .extend_from_slice(&[px[0], px[1], px[2], scale(px[3], cover)]);
            let cut = (radius - LAP - r + 0.5).clamp(0.0, 1.0);
            shell.rgba[at + 3] = scale(px[3], 1.0 - cut);
        }
    }
    Some(SpinFaces {
        disc: padded(&disc, TURN_PAD),
        shell,
    })
}

/// Where a medium's disc is drawn over its face, x, y, w, h as fractions of the face, padding
/// and all.
pub fn spin_at(media: Media) -> Option<(f32, f32, f32, f32)> {
    let (wx, wy, ww, wh) = media.window()?;
    let (w, h) = media.size();
    let pad = TURN_PAD as f32;
    Some((
        (wx as f32 - pad) / w as f32,
        (wy as f32 - pad) / h as f32,
        (ww as f32 + 2.0 * pad) / w as f32,
        (wh as f32 + 2.0 * pad) / h as f32,
    ))
}

fn scale(alpha: u8, by: f32) -> u8 {
    (alpha as f32 * by).round() as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cart::cart_face;
    use slot_store::Platform;

    fn umd() -> Cart {
        Cart {
            platform: Platform::Psp,
            stem: "Lumines".into(),
            rom: "Games/PSP/Lumines.iso".into(),
            label: None,
            code: String::new(),
            shell: None,
            title: "LUMINES".into(),
        }
    }

    #[test]
    fn only_a_umd_splits_its_face() {
        let mut disc = umd();
        disc.platform = Platform::PlayStation;
        assert!(
            spin_faces(&disc, &cart_face(&disc)).is_none(),
            "a bare disc split"
        );
        assert!(spin_faces(&umd(), &cart_face(&umd())).is_some());
    }

    #[test]
    fn the_disc_over_the_cut_shell_makes_up_the_face() {
        let cart = umd();
        let face = cart_face(&cart);
        let s = spin_faces(&cart, &face).expect("the UMD split");
        let (wx, wy, ww, wh) = Media::Umd.window().unwrap();
        let w = (ww + 2 * TURN_PAD) as usize;
        let pad = TURN_PAD as usize;
        let mut worst = 0;
        for y in 0..face.h {
            for x in 0..face.w {
                let at = ((y * face.w + x) * 4) as usize;
                let shell = &s.shell.rgba[at..at + 4];
                let under = match (x.checked_sub(wx), y.checked_sub(wy)) {
                    (Some(dx), Some(dy)) if dx < ww && dy < wh => {
                        let d = ((dy as usize + pad) * w + dx as usize + pad) * 4;
                        &s.disc.rgba[d..d + 4]
                    }
                    _ => &[0, 0, 0, 0][..],
                };
                // The shell over the disc, straight alpha, as the compositor blends them.
                let (a, b) = (shell[3] as f32 / 255.0, under[3] as f32 / 255.0);
                let alpha = a + b * (1.0 - a);
                worst = worst.max((alpha * 255.0 - face.rgba[at + 3] as f32).abs() as u32);
                if face.rgba[at + 3] == 255 {
                    for c in 0..3 {
                        let mix = (shell[c] as f32 * a + under[c] as f32 * b * (1.0 - a)) / alpha;
                        worst = worst.max((mix - face.rgba[at + c] as f32).abs() as u32);
                    }
                }
            }
        }
        assert!(worst <= 2, "the split face is off the whole by {worst}");
    }

    #[test]
    fn the_shell_is_open_at_its_window_and_the_disc_ends_at_its_rim() {
        let cart = umd();
        let s = spin_faces(&cart, &cart_face(&cart)).unwrap();
        let (wx, wy, ww, wh) = Media::Umd.window().unwrap();
        let shell = |x: u32, y: u32| s.shell.rgba[((y * s.shell.w + x) * 4 + 3) as usize];
        assert_eq!(
            shell(wx + ww / 2, wy + wh / 2),
            0,
            "the hub is under plastic"
        );
        assert_eq!(
            shell(wx + ww / 2, wy + wh / 10),
            0,
            "the label is under plastic"
        );
        assert_eq!(
            shell(wx + 2, wy + wh - 3),
            255,
            "the plastic past the window was cut"
        );
        let disc = |x: u32, y: u32| s.disc.rgba[((y * s.disc.w + x) * 4 + 3) as usize];
        let pad = TURN_PAD;
        assert_eq!(disc(pad + ww / 2, pad + wh / 2), 255, "the disc has no hub");
        assert_eq!(disc(pad + 2, pad + 2), 0, "the disc is square");
        assert_eq!(disc(0, s.disc.h / 2), 0, "the padding was painted");
    }

    #[test]
    fn the_disc_sits_on_its_window() {
        let (x, y, w, h) = spin_at(Media::Umd).unwrap();
        let (sw, sh) = Media::Umd.size();
        let (wx, wy, ww, wh) = Media::Umd.window().unwrap();
        let pad = TURN_PAD as f32;
        assert!((x * sw as f32 + pad - wx as f32).abs() < 1e-3);
        assert!((y * sh as f32 + pad - wy as f32).abs() < 1e-3);
        assert!((w * sw as f32 - 2.0 * pad - ww as f32).abs() < 1e-3);
        assert!((h * sh as f32 - 2.0 * pad - wh as f32).abs() < 1e-3);
        assert_eq!(spin_at(Media::Disc), None, "a bare disc turns whole");
    }
}
