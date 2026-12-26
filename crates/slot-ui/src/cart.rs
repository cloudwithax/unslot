use std::path::PathBuf;

use slot_store::gb::Class;
use slot_store::{Cart, Outline, Platform};

use crate::art;
use crate::bitmaps::{self, Mould};
use crate::board::{BOARD_H, BOARD_W};
use crate::media::Media;
use crate::shell::{shell_for, Finish, Shell};
use crate::silhouette::{cart_mask, gb_cart_mask, GbShell};
use crate::text;

pub const CART_W: u32 = 360;
pub const CART_H: u32 = (CART_W * SEATED_H + SEATED_W / 2) / SEATED_W;

pub const GB_CART_W: u32 = 312;

pub const GB_CART_H: u32 = (GB_CART_W * GB_SEATED_H + SEATED_W / 2) / SEATED_W;

/// The GBA cart's label box, as drawn in `assets/gba_neutral.png`: x 48..312, y 50..186
/// of 360x212.
pub const fn label_panel(w: u32, h: u32) -> (u32, u32, u32, u32) {
    (
        (w * 133 + 500) / 1000,
        (h * 236 + 500) / 1000,
        (w * 867 + 500) / 1000,
        (h * 877 + 500) / 1000,
    )
}

pub const LABEL_WELL: [u8; 3] = [0x8d, 0x8d, 0x90];

pub const LABEL_X: u32 = label_panel(CART_W, CART_H).0;
pub const LABEL_Y: u32 = label_panel(CART_W, CART_H).1;
pub const LABEL_W: u32 = label_panel(CART_W, CART_H).2 - LABEL_X;
pub const LABEL_H: u32 = label_panel(CART_W, CART_H).3 - LABEL_Y;

pub const fn gb_label_panel(w: u32, h: u32) -> (u32, u32, u32, u32) {
    (
        (w * 147 + 500) / 1000,
        (h * 291 + 500) / 1000,
        (w * 854 + 500) / 1000,
        (h * 868 + 500) / 1000,
    )
}

pub const GB_LABEL_X: u32 = gb_label_panel(GB_CART_W, GB_CART_H).0;
pub const GB_LABEL_Y: u32 = gb_label_panel(GB_CART_W, GB_CART_H).1;
pub const GB_LABEL_W: u32 = gb_label_panel(GB_CART_W, GB_CART_H).2 - GB_LABEL_X;
pub const GB_LABEL_H: u32 = gb_label_panel(GB_CART_W, GB_CART_H).3 - GB_LABEL_Y;

/// The Game Boy Color pak's label box: exactly the flat label well drawn in
/// `assets/gbc_neutral.png`, x 45..267, y 110..308 of 312x337. It is the same 223x199
/// well as the Game Boy's (x 44..266, y 95..293), 1px right and 15px lower.
pub const GBC_LABEL_X: u32 = 45;
pub const GBC_LABEL_Y: u32 = 110;
pub const GBC_LABEL_W: u32 = 223;
pub const GBC_LABEL_H: u32 = 199;

const PAD: u32 = 10;
const MAX_LINES: usize = 3;
const MIN_PX: f32 = 10.0;

pub struct CartFace {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
}

struct Spec {
    w: u32,
    h: u32,
    label: (u32, u32, u32, u32),
    /// Where on the label box a label may print, when that is less than all of it.
    label_mask: Option<&'static [u8]>,
    mask: &'static [u8],
    mould: Mould,
    paint: &'static [u8],
}

pub fn gb_shell_of(cart: &Cart) -> Option<GbShell> {
    if !matches!(cart.platform, Platform::Gb | Platform::Gbc) {
        return None;
    }
    Some(match cart.shell.map(|c| c.outline) {
        Some(Outline::Notched) => GbShell::Notched,
        Some(Outline::Rounded) => GbShell::Rounded,
        _ => match slot_store::gb::cached_class(&cart.rom) {
            Class::ColourOnly => GbShell::Rounded,
            Class::Original | Class::DualMode => GbShell::Notched,
        },
    })
}

fn gb_mould(shell: GbShell) -> Mould {
    match shell {
        GbShell::Notched => Mould::Notched,
        GbShell::Rounded => Mould::Rounded,
    }
}

pub fn mould_of(cart: &Cart) -> Mould {
    match gb_shell_of(cart) {
        Some(GbShell::Notched) => Mould::Notched,
        Some(GbShell::Rounded) => Mould::Rounded,
        None => Mould::of(cart.platform),
    }
}

pub fn label_rect(mould: Mould) -> (f32, f32, f32, f32) {
    let s = spec(mould);
    let (x, y, w, h) = s.label;
    (
        x as f32 / s.w as f32,
        y as f32 / s.h as f32,
        w as f32 / s.w as f32,
        h as f32 / s.h as f32,
    )
}

fn spec(mould: Mould) -> Spec {
    match mould {
        Mould::Gba => Spec {
            w: CART_W,
            h: CART_H,
            label: (LABEL_X, LABEL_Y, LABEL_W, LABEL_H),
            label_mask: None,
            mask: cart_mask(),
            mould,
            paint: bitmaps::gba_cart(),
        },
        Mould::Notched => Spec {
            w: GB_CART_W,
            h: GB_CART_H,
            label: (GB_LABEL_X, GB_LABEL_Y, GB_LABEL_W, GB_LABEL_H),
            label_mask: None,
            mask: gb_cart_mask(GbShell::Notched),
            mould,
            paint: bitmaps::gb_cart(),
        },
        Mould::Rounded => Spec {
            w: GB_CART_W,
            h: GB_CART_H,
            label: (GBC_LABEL_X, GBC_LABEL_Y, GBC_LABEL_W, GBC_LABEL_H),
            label_mask: None,
            mask: gb_cart_mask(GbShell::Rounded),
            mould,
            paint: bitmaps::gbc_cart(),
        },
        Mould::Media(m) => {
            let (w, h) = m.size();
            Spec {
                w,
                h,
                label: m.label(),
                label_mask: m.label_mask(),
                mask: m.mask(),
                mould,
                paint: m.neutral(),
            }
        }
    }
}

pub const SEATED_W: u32 = 240;
const SEATED_H: u32 = 141;
const GB_SEATED_H: u32 = 259;

pub fn seated_box(platform: Platform) -> (u32, u32) {
    match Mould::of(platform) {
        Mould::Gba => (SEATED_W, SEATED_H),
        Mould::Notched | Mould::Rounded => (SEATED_W, GB_SEATED_H),
        Mould::Media(m) => m.seated(SEATED_W),
    }
}

pub fn cart_box(platform: Platform) -> (u32, u32) {
    let s = spec(Mould::of(platform));
    (s.w, s.h)
}

/// The shadow a mould casts on the shelf behind a cart that is not the one in front.
pub fn mould_shadow(mould: Mould) -> CartFace {
    let s = spec(mould);
    shadow(s.w, s.h, s.mask)
}

fn shadow(w: u32, h: u32, mask: &[u8]) -> CartFace {
    let mut rgba = Vec::with_capacity((w * h * 4) as usize);
    for cover in mask {
        rgba.extend_from_slice(&[0, 0, 0, *cover]);
    }
    CartFace { rgba, w, h }
}

pub fn cart_face(cart: &Cart) -> CartFace {
    let (w, h) = face_size(cart);
    if let Some(rgba) = render_of(cart).and_then(|p| art::contain(&p, w, h)) {
        return CartFace { rgba, w, h };
    }
    let (lw, lh) = label_size(cart);
    let art = cart.label.as_deref().and_then(|p| art::cover(p, lw, lh));
    cart_face_with(cart, art)
}

pub fn is_clear(cart: &Cart) -> bool {
    mould_of(cart).has_clear() && shell_for(cart).finish != Finish::Solid
}

/// Whether the shelf draws this cart's coloured interior under its plastic: any clear cart, but
/// for one drawn from a picture of the real thing.
pub fn shows_interior(cart: &Cart) -> bool {
    is_clear(cart) && render_of(cart).is_none()
}

/// The back plastic, with the game's colour blended onto it by the same overlay as the shells, at
/// 80% opacity. A GBA cart uses `gba_interior.png`, a Game Boy pak `gb_interior.png`, and a Game
/// Boy Color pak `gbc_interior.png`. Same size as that cart's board and face.
pub fn cart_interior(cart: &Cart) -> CartFace {
    let colour = shell_for(cart).colour;
    let (src, w, h, mask) = match gb_shell_of(cart) {
        None => (bitmaps::gba_interior(), BOARD_W, BOARD_H, None),
        Some(shell) => {
            let s = spec(gb_mould(shell));
            let src = match shell {
                GbShell::Notched => bitmaps::gb_interior(),
                GbShell::Rounded => bitmaps::gbc_interior(),
            };
            (src, s.w, s.h, Some(s.mask))
        }
    };
    let mut rgba = src.to_vec();
    for (i, px) in rgba.chunks_exact_mut(4).enumerate() {
        if let Some(mask) = mask {
            px[3] = ((px[3] as u32 * mask[i] as u32 + 127) / 255) as u8;
        }
        if px[3] == 0 {
            continue;
        }
        for c in 0..3 {
            px[c] = overlay(px[c], colour[c]);
        }
        px[3] = ((u32::from(px[3]) * u32::from(CLEAR_ALPHA) + 127) / 255) as u8;
    }
    CartFace { rgba, w, h }
}

/// The board a clear cart's plastic is drawn over, between the back and front shells. A GBA cart
/// gets `board.png`. A pak gets `gb_board.png`, cut to the notched or rounded outline.
pub fn cart_backing(shell: Option<GbShell>) -> CartFace {
    let Some(shell) = shell else {
        return CartFace {
            rgba: bitmaps::board().to_vec(),
            w: BOARD_W,
            h: BOARD_H,
        };
    };
    let s = spec(gb_mould(shell));
    let mut rgba = bitmaps::gb_board().to_vec();
    for (px, cover) in rgba.chunks_exact_mut(4).zip(s.mask) {
        px[3] = ((px[3] as u32 * *cover as u32 + 127) / 255) as u8;
    }
    CartFace {
        rgba,
        w: s.w,
        h: s.h,
    }
}

/// Where the scraper keeps a picture of a game's real cart, beside its label.
pub const RENDERS: &str = "Renders";

/// Whether ScreenScraper's picture of a system's media is one game's own cart, card or disc. The
/// arcade's is a board or a cabinet, Game & Watch's the whole machine, and the computers' and
/// fantasy consoles' a box set, a pile of disks or nothing real at all.
pub fn has_real_media(platform: Platform) -> bool {
    !matches!(
        platform,
        Platform::Arcade
            | Platform::Cps1
            | Platform::Cps2
            | Platform::Cps3
            | Platform::GameAndWatch
            | Platform::Atari800
            | Platform::AtariSt
            | Platform::Commodore64
            | Platform::Amiga
            | Platform::ZxSpectrum
            | Platform::AmstradCpc
            | Platform::Dos
            | Platform::Pc98
            | Platform::X68000
            | Platform::ScummVm
            | Platform::Pico8
            | Platform::Tic80
            | Platform::Ports
            | Platform::Apps
    )
}

/// The picture of the game's real cart on disk (`Renders/<the label's name>`), ignoring whether
/// a custom shell choice has overridden it for display.
pub fn raw_render_of(cart: &Cart) -> Option<PathBuf> {
    if !has_real_media(cart.platform) {
        return None;
    }
    let label = cart.label.as_deref()?;
    let path = label.parent()?.join(RENDERS).join(label.file_name()?);
    path.is_file().then_some(path)
}

/// The picture of the game's real cart, drawn whole in place of the modelled one, when the
/// scraper found one and the player has not chosen a custom shell in Cart Studio.
pub fn render_of(cart: &Cart) -> Option<PathBuf> {
    if cart.shell.is_some() {
        return None;
    }
    raw_render_of(cart)
}

/// The size of a cart's face: its mould's, or for a picture of the real cart, the picture fitted
/// as wide as a GBA cart at most and as tall as a Game Boy pak at most, so every system's real
/// cart stands as big as the Game Boy family's do.
pub fn face_size(cart: &Cart) -> (u32, u32) {
    if let Some((w, h)) = render_of(cart).and_then(|p| art::png_size(&p)) {
        let scale = (CART_W as f32 / w as f32).min(GB_CART_H as f32 / h as f32);
        return (
            ((w as f32 * scale).round() as u32).clamp(1, CART_W),
            ((h as f32 * scale).round() as u32).clamp(1, GB_CART_H),
        );
    }
    let s = spec(mould_of(cart));
    (s.w, s.h)
}

/// The size a face of `w` by `h` is drawn at once it sits in the slot: as wide as a seated cart,
/// unless that would stand taller than a seated Game Boy pak.
pub fn seated_size((w, h): (u32, u32)) -> (u32, u32) {
    let tall = (SEATED_W * h + w / 2) / w;
    if tall <= GB_SEATED_H {
        return (SEATED_W, tall);
    }
    ((GB_SEATED_H * w + h / 2) / h, GB_SEATED_H)
}

pub fn label_size(cart: &Cart) -> (u32, u32) {
    let (_, _, lw, lh) = spec(mould_of(cart)).label;
    (lw, lh)
}

pub fn mould_size(mould: Mould) -> (u32, u32) {
    let s = spec(mould);
    (s.w, s.h)
}

pub fn label_box(mould: Mould) -> (u32, u32, u32, u32) {
    spec(mould).label
}

/// A cart's modelled shell with no label pasted on it, clipped to its silhouette.
pub fn bare_face(cart: &Cart) -> CartFace {
    let s = spec(mould_of(cart));
    let mut face = shell_face(&s, &shell_for(cart));
    clip_to_silhouette(&s, &mut face);
    face
}

/// The generated text label for `cart` on a custom RGB ground colour.
pub fn generated_label_colored(cart: &Cart, bg: [u8; 3]) -> Vec<u8> {
    let s = spec(mould_of(cart));
    generated_label_with(&s, &label_text(cart), bg)
}

pub fn cart_face_with(cart: &Cart, art: Option<Vec<u8>>) -> CartFace {
    let s = spec(mould_of(cart));
    let mut face = shell_face(&s, &shell_for(cart));
    let label = match art {
        Some(rgba) => rgba,
        None if cart.platform == Platform::Apps => app_label(&s, &label_text(cart)),
        None => generated_label(&s, &label_text(cart)),
    };
    paste_label(&s, &mut face, &label);
    if cart.platform == Platform::Pico8 {
        crate::pico8_strip::print_strip(&mut face.rgba, face.w, &label_text(cart));
    }
    clip_to_silhouette(&s, &mut face);
    face
}

fn clip_to_silhouette(s: &Spec, face: &mut CartFace) {
    for (px, cover) in face.rgba.chunks_exact_mut(4).zip(s.mask) {
        px[3] = ((px[3] as u32 * *cover as u32 + 127) / 255) as u8;
    }
}

pub fn label_colour(title: &str) -> [u8; 3] {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in title.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hsv_to_rgb((h % 360) as f32, 0.52, 0.74)
}

pub fn label_text(cart: &Cart) -> String {
    clean_label(cart.shelf_name())
}

pub fn clean_label(stem: &str) -> String {
    let mut bare = String::with_capacity(stem.len());
    let mut depth = 0u32;
    for ch in stem.chars() {
        match ch {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            _ if depth == 0 => bare.push(ch),
            _ => {}
        }
    }

    let mut out = String::with_capacity(bare.len());
    for word in bare.split_whitespace().filter(|w| *w != "-") {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(word);
    }
    if out.is_empty() {
        stem.to_string()
    } else {
        out
    }
}

pub fn label_tags(stem: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0u32;
    let mut cur = String::new();
    for ch in stem.chars() {
        match ch {
            '(' | '[' => {
                depth += 1;
                if depth == 1 {
                    cur.clear();
                    continue;
                }
            }
            ')' | ']' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    let t = cur.trim();
                    if !t.is_empty() {
                        out.push(t.to_string());
                    }
                    continue;
                }
            }
            _ => {}
        }
        if depth >= 1 {
            cur.push(ch);
        }
    }
    out
}

fn luma(px: &[u8]) -> u32 {
    (px[0] as u32 * 77 + px[1] as u32 * 150 + px[2] as u32 * 29) >> 8
}

fn shade_of(paint: &[u8], w: u32, h: u32, label: (u32, u32, u32, u32)) -> Vec<u32> {
    let (lx, ly, lw, lh) = label;
    let mut sum = 0u64;
    let mut n = 0u64;
    for y in 0..h {
        for x in 0..w {
            let i = ((y * w + x) * 4) as usize;
            if paint[i + 3] < 128 {
                continue;
            }
            let on_label = (lx..lx + lw).contains(&x) && (ly..ly + lh).contains(&y);
            if on_label {
                continue;
            }
            sum += u64::from(luma(&paint[i..]));
            n += 1;
        }
    }
    let mean = (sum / n.max(1)).max(1) as u32;
    paint
        .chunks_exact(4)
        .map(|px| (luma(px) * 256 / mean).clamp(176, 256))
        .collect()
}

/// The neutral shell asset for a mould: 50% grey plastic with the console name embossed on the
/// shoulder and the grey label box. `clear` makes the see-through variant, which is its own
/// asset with a rim and a sheen. The game's colour is blended on by `overlay`.
pub fn neutral_shell(mould: Mould, clear: bool) -> Vec<u8> {
    let s = spec(mould);
    assert_eq!(
        s.paint.len(),
        (s.w * s.h * 4) as usize,
        "cartridge template is not {}x{}",
        s.w,
        s.h
    );
    let shade = shade_of(s.paint, s.w, s.h, s.label);
    let mut rgba = vec![0u8; (s.w * s.h * 4) as usize];
    let inside = |x: i64, y: i64| {
        (0..i64::from(s.w)).contains(&x)
            && (0..i64::from(s.h)).contains(&y)
            && s.mask[(y * i64::from(s.w) + x) as usize] >= 128
    };
    for (i, (dst, shade)) in rgba.chunks_exact_mut(4).zip(shade).enumerate() {
        let (x, y) = ((i as u32 % s.w) as i64, (i as u32 / s.w) as i64);
        let grey = if clear {
            // Glassy plastic: flat 50% grey body, a darker rim where the walls are thick, and a
            // faint lighter diagonal sheen across the face.
            let rim = (1..=CLEAR_RIM as i64).find(|d| {
                ![(x - d, y), (x + d, y), (x, y - d), (x, y + d)]
                    .iter()
                    .all(|&(px, py)| inside(px, py))
            });
            let sheen = (x + y - i64::from(s.w) / 3).abs() < i64::from(s.w) / 14;
            match (rim, sheen) {
                (Some(_), _) => NEUTRAL - 28,
                (None, true) => NEUTRAL + 24,
                (None, false) => NEUTRAL,
            }
        } else {
            // The mould's shading (256 is unshaded) falls below 50% grey.
            NEUTRAL - ((256 - shade.min(256)) / 2) as u8
        };
        dst.copy_from_slice(&[grey, grey, grey, 255]);
    }
    let mut face = CartFace {
        rgba,
        w: s.w,
        h: s.h,
    };
    clip_to_silhouette(&s, &mut face);
    dress(&s, &mut face.rgba);
    face.rgba
}

fn dress(s: &Spec, rgba: &mut [u8]) {
    let (x0, y0, lw, lh) = s.label;
    for y in y0..y0 + lh {
        for x in x0..x0 + lw {
            let i = ((y * s.w + x) * 4) as usize;
            if rgba[i + 3] == 0 {
                continue;
            }
            rgba[i..i + 3].copy_from_slice(&LABEL_WELL);
        }
    }
    let title = match s.mould {
        Mould::Gba => "GAME BOY ADVANCE",
        Mould::Notched => "GAME BOY",
        Mould::Rounded => "GAME BOY COLOR",
        // Their renders carry their own relief and no console name.
        Mould::Media(_) => return,
    };
    stamp_console(rgba, s.w, s.h, title, y0);
}

fn stamp_console(rgba: &mut [u8], w: u32, h: u32, title: &str, label_top: u32) {
    let Some(font) = text::label_font() else {
        return;
    };
    let band = label_top.max(1);
    let layout = text::fit_box(font, title, w as f32 * 0.72, band as f32, 2, 26.0, 9.0);
    let cov = text::coverage(w, band, &layout);
    let mut ink_top = band;
    let mut ink_bottom = 0u32;
    for y in 0..band {
        let row = &cov[(y * w) as usize..(y * w + w) as usize];
        if row.iter().any(|a| *a > 0) {
            ink_top = ink_top.min(y);
            ink_bottom = y;
        }
    }
    if ink_bottom < ink_top {
        return;
    }
    let text_h = ink_bottom - ink_top + 1;
    let dest_top = label_top.saturating_sub(3 + text_h);
    for y in ink_top..=ink_bottom {
        let dy = dest_top + (y - ink_top);
        if dy >= h {
            continue;
        }
        for x in 0..w {
            let a = cov[(y * w + x) as usize] as u32;
            if a == 0 {
                continue;
            }
            let i = ((dy * w + x) * 4) as usize;
            if rgba[i + 3] == 0 {
                continue;
            }
            let base = [rgba[i], rgba[i + 1], rgba[i + 2]];
            let ink = relief(base);
            for c in 0..3 {
                rgba[i + c] = ((ink[c] as u32 * a + base[c] as u32 * (255 - a)) / 255) as u8;
            }
        }
    }
}

/// The embossed name is a darker grey than the plastic around it; the overlay then darkens
/// whatever colour the game sets by the same proportion.
fn relief(px: [u8; 3]) -> [u8; 3] {
    px.map(|c| (c as u32 * 3 / 5) as u8)
}

const CLEAR_RIM: u32 = 5;

/// How much of a clear shell is opaque: 80%.
const CLEAR_ALPHA: u8 = 204;

/// The neutral shell's flat plastic: 50% grey, the level that leaves the game's colour as it is.
const NEUTRAL: u8 = 128;

/// Photoshop's Overlay blend of one channel: the neutral shell is the base layer and the game's
/// colour the blend layer. A base of 50% grey gives the colour exactly, a darker base darkens it
/// toward black and a lighter base lightens it toward white, so the shell's highlights, shadows
/// and embossed console name all follow whatever colour the game sets.
fn overlay(base: u8, colour: u8) -> u8 {
    let (base, colour) = (i32::from(base), i32::from(colour));
    let out = if base >= i32::from(NEUTRAL) {
        colour + ((255 - colour) * (base - i32::from(NEUTRAL)) + 63) / 127
    } else {
        colour - (colour * (i32::from(NEUTRAL) - base) + 64) / i32::from(NEUTRAL)
    };
    out.clamp(0, 255) as u8
}

fn shell_face(s: &Spec, shell: &Shell) -> CartFace {
    let clear = shell.finish != Finish::Solid;
    let src = bitmaps::shell_asset(s.mould, clear);
    assert_eq!(
        src.len(),
        (s.w * s.h * 4) as usize,
        "shell bitmap is not {}x{}",
        s.w,
        s.h
    );
    let mut rgba = src.to_vec();
    // The neutral asset is blended with the game's colour everywhere but the label box, which
    // stays the grey of the asset. A clear shell is its own asset with real transparency: what the
    // compositor drew underneath (the board) shows through and stays put while the shell moves.
    // The label box stays opaque.
    let (lx, ly, lw, lh) = s.label;
    for y in 0..s.h {
        for x in 0..s.w {
            let on_label = (lx..lx + lw).contains(&x) && (ly..ly + lh).contains(&y);
            let i = ((y * s.w + x) * 4) as usize;
            if !on_label {
                for c in 0..3 {
                    rgba[i + c] = overlay(rgba[i + c], shell.colour[c]);
                }
            }
            // The asset's own alpha is kept: its transparent corners and sides hold stray RGB
            // (often white), and only the alpha stops that being drawn.
            let own = u32::from(rgba[i + 3]);
            rgba[i + 3] = if on_label {
                255
            } else if clear {
                ((own * u32::from(CLEAR_ALPHA) + 127) / 255) as u8
            } else {
                own as u8
            };
        }
    }
    if shell.finish == Finish::Glitter {
        for y in 0..s.h {
            for x in 0..s.w {
                if !fleck(x, y) {
                    continue;
                }
                let i = ((y * s.w + x) * 4) as usize;
                if rgba[i + 3] == 0 {
                    continue;
                }
                let body = [rgba[i], rgba[i + 1], rgba[i + 2]];
                rgba[i..i + 3].copy_from_slice(&lerp(body, [0xff; 3], 100, 255));
                rgba[i + 3] = 255;
            }
        }
    }
    CartFace {
        rgba,
        w: s.w,
        h: s.h,
    }
}

fn fleck(x: u32, y: u32) -> bool {
    let mut h = x.wrapping_mul(0x9e37_79b9) ^ y.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    h.is_multiple_of(100)
}

fn lerp(a: [u8; 3], b: [u8; 3], num: u32, den: u32) -> [u8; 3] {
    let mut out = [0u8; 3];
    for c in 0..3 {
        out[c] = ((a[c] as u32 * (den - num) + b[c] as u32 * num) / den) as u8;
    }
    out
}

fn generated_label(s: &Spec, title: &str) -> Vec<u8> {
    generated_label_with(s, title, label_colour(title))
}

fn generated_label_with(s: &Spec, title: &str, bg: [u8; 3]) -> Vec<u8> {
    let (_, _, lw, lh) = s.label;
    let mut rgba = Vec::with_capacity((lw * lh * 4) as usize);
    for _ in 0..lw * lh {
        rgba.extend_from_slice(&[bg[0], bg[1], bg[2], 255]);
    }

    if let Some(font) = text::label_font() {
        // A disc has its hole where a label's title would sit, so its title goes in the band
        // of print above the hub instead.
        let (top, lh) = match s.mould {
            Mould::Media(Media::Disc) => ((lh as f32 * 0.07) as u32, (lh as f32 * 0.27) as u32),
            _ => (0, lh),
        };
        let (max_px, max_h) = match s.mould {
            Mould::Gba => (lh as f32 / (MAX_LINES as f32 * 1.36), f32::INFINITY),
            Mould::Notched | Mould::Rounded | Mould::Media(_) => {
                let room = (lh - 2 * PAD) as f32;
                (room / MAX_LINES as f32, room)
            }
        };
        // The band above a disc's hub narrows to its rim, so a disc's title is made narrower
        // until none of it falls off the print.
        let mut max_w = (lw - 2 * PAD) as f32;
        let layout = loop {
            let layout = text::fit_box(font, title, max_w, max_h, MAX_LINES, max_px, MIN_PX);
            let off_print = |mask: &[u8]| {
                let inked = text::coverage(lw, lh, &layout);
                let print = &mask[(top * lw) as usize..];
                inked.iter().zip(print).any(|(a, p)| *a > 0 && *p < 128)
            };
            match s.label_mask {
                Some(mask)
                    if s.mould == Mould::Media(Media::Disc)
                        && max_w > lw as f32 / 4.0
                        && off_print(mask) =>
                {
                    max_w *= 0.9
                }
                _ => break layout,
            }
        };
        let band = (top * lw * 4) as usize..((top + lh) * lw * 4) as usize;
        text::draw_centred(&mut rgba[band], lw, lh, &layout, ink(bg));
    }
    rgba
}

/// Built-in app cartridge label: dark matte slate ground with a subtle top accent stripe, a
/// centred icon glyph from the symbols font, and the app name printed underneath.
fn app_label(s: &Spec, title: &str) -> Vec<u8> {
    use crate::app_pages::{
        Glyph, BOOKS_ACCENT, BROWSER_ACCENT, FILES_ACCENT, GALLERY_ACCENT, MANUALS_ACCENT,
        MUSIC_ACCENT,
    };

    let (_, _, lw, lh) = s.label;
    let (glyph, accent) = match title {
        "Files" => (Glyph::Folder, FILES_ACCENT),
        "Books" => (Glyph::Book, BOOKS_ACCENT),
        "Manuals" => (Glyph::Text, MANUALS_ACCENT),
        "Gallery" => (Glyph::Pictures, GALLERY_ACCENT),
        "Music" => (Glyph::Music, MUSIC_ACCENT),
        "Browser" => (Glyph::Globe, BROWSER_ACCENT),
        _ => (Glyph::Card, [0xb0, 0xb2, 0xbc]),
    };

    const GROUND: [u8; 3] = [0x22, 0x23, 0x28];
    const BORDER: [u8; 3] = [0x16, 0x17, 0x1b];
    const BADGE: [u8; 3] = [0x2b, 0x2c, 0x33];
    const TITLE_INK: [u8; 3] = [0xf0, 0xed, 0xe6];

    let mut rgba = Vec::with_capacity((lw * lh * 4) as usize);
    for _ in 0..lw * lh {
        rgba.extend_from_slice(&[GROUND[0], GROUND[1], GROUND[2], 255]);
    }

    let mut blend_px = |x: i32, y: i32, c: [u8; 3], a: u8| {
        if a == 0 || x < 0 || y < 0 || x >= lw as i32 || y >= lh as i32 {
            return;
        }
        let i = ((y as u32 * lw + x as u32) * 4) as usize;
        let a = u32::from(a);
        let inv = 255 - a;
        for ch in 0..3 {
            rgba[i + ch] =
                ((u32::from(c[ch]) * a + u32::from(rgba[i + ch]) * inv + 127) / 255) as u8;
        }
        rgba[i + 3] = 255;
    };

    // Thin dark rim round the label and a muted top accent band.
    let stripe_h = (lh / 32).max(4);
    for y in 0..lh {
        for x in 0..lw {
            if y < stripe_h {
                blend_px(x as i32, y as i32, accent, 210);
            } else if x < 2 || x >= lw - 2 || y >= lh - 2 {
                blend_px(x as i32, y as i32, BORDER, 255);
            }
        }
    }

    // Recessed rounded square behind the icon.
    let icon_band_top = stripe_h + 10;
    let icon_band_h = (lh * 58 / 100).saturating_sub(stripe_h);
    let badge_side = icon_band_h.min(lw.saturating_sub(48)).max(48);
    let bx = (lw - badge_side) / 2;
    let by = icon_band_top + (icon_band_h.saturating_sub(badge_side)) / 2;
    let radius = (badge_side / 6).max(8) as f32;
    for py in 0..badge_side {
        for px in 0..badge_side {
            let fx = (px as f32 + 0.5).min(badge_side as f32 - (px as f32 + 0.5));
            let fy = (py as f32 + 0.5).min(badge_side as f32 - (py as f32 + 0.5));
            let cover = if fx < radius && fy < radius {
                let d = (radius - fx).hypot(radius - fy);
                (radius - d + 0.5).clamp(0.0, 1.0)
            } else {
                1.0
            };
            if cover > 0.0 {
                blend_px(
                    (bx + px) as i32,
                    (by + py) as i32,
                    BADGE,
                    (cover * 255.0).round() as u8,
                );
            }
        }
    }

    // Crisp app icon centred in the badge.
    if let Some(sym) = crate::icon::symbols_font() {
        let icon_px = (badge_side as f32 * 0.62).max(24.0);
        let (m, cov) = sym.rasterize(glyph.char(), icon_px);
        let cx = (bx + badge_side / 2) as i32;
        let cy = (by + badge_side / 2) as i32;
        let x0 = cx - m.width as i32 / 2;
        let y0 = cy - m.height as i32 / 2;
        for gy in 0..m.height {
            for gx in 0..m.width {
                let a = cov[gy * m.width + gx];
                if a > 0 {
                    blend_px(x0 + gx as i32, y0 + gy as i32, accent, a);
                }
            }
        }
    }

    // App title centred cleanly underneath the icon badge.
    if let Some(font) = text::label_font() {
        let text_top = by + badge_side + 4;
        let text_h = lh.saturating_sub(text_top + 6).max(1);
        let max_w = lw.saturating_sub(2 * PAD) as f32;
        let max_px = (text_h as f32 * 0.62).clamp(MIN_PX, 28.0);
        let layout = text::fit_box(font, title, max_w, text_h as f32, 1, max_px, MIN_PX);
        let band = (text_top * lw * 4) as usize..((text_top + text_h) * lw * 4) as usize;
        text::draw_centred(&mut rgba[band], lw, text_h, &layout, TITLE_INK);
    }

    rgba
}

fn ink(bg: [u8; 3]) -> [u8; 3] {
    let luma = 0.2126 * bg[0] as f32 + 0.7152 * bg[1] as f32 + 0.0722 * bg[2] as f32;
    if luma > 140.0 {
        [0x1a, 0x18, 0x16]
    } else {
        [0xf4, 0xf1, 0xea]
    }
}

fn paste_label(s: &Spec, face: &mut CartFace, label: &[u8]) {
    let (lx, ly, lw, lh) = s.label;
    for y in 0..lh {
        for x in 0..lw {
            let src = ((y * lw + x) * 4) as usize;
            let print = s.label_mask.map_or(255, |m| m[(y * lw + x) as usize]) as u32;
            let a = (label[src + 3] as u32 * print + 127) / 255;
            if a == 0 {
                continue;
            }
            let d = (((y + ly) * s.w + x + lx) * 4) as usize;
            for c in 0..3 {
                face.rgba[d + c] =
                    ((label[src + c] as u32 * a + face.rgba[d + c] as u32 * (255 - a) + 127) / 255)
                        as u8;
            }
        }
    }
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0).round() as u8,
        ((g + m) * 255.0).round() as u8,
        ((b + m) * 255.0).round() as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_title_stays_on_the_discs_print() {
        let s = spec(Mould::Media(Media::Disc));
        let title = "TOUHOU 6 EMBODIMENT OF SCARLET DEVIL";
        let bg = label_colour(title);
        let label = generated_label(&s, title);
        let mask = s.label_mask.expect("the disc has a ring");
        let off = label
            .chunks(4)
            .zip(mask)
            .filter(|(px, p)| **p < 128 && px[..3] != bg)
            .count();
        assert_eq!(off, 0, "{off} pixels of the title are off the disc");
    }

    #[test]
    fn app_carts_use_nes_grey_shell_and_draw_an_icon_on_their_label() {
        let cart = Cart {
            platform: Platform::Apps,
            stem: "Files".into(),
            title: String::new(),
            code: String::new(),
            rom: PathBuf::new(),
            label: None,
            shell: None,
        };
        assert_eq!(shell_for(&cart).colour, Media::Nes.colour());
        let s = spec(mould_of(&cart));
        let label = app_label(&s, "Files");
        let (_, _, lw, lh) = s.label;
        // Upper half (inside the icon badge) must contain accented icon pixels, not just a flat
        // text-only fill.
        let accent = crate::app_pages::FILES_ACCENT;
        let icon_pixels = (lh / 5..lh * 3 / 5)
            .flat_map(|y| (lw / 4..lw * 3 / 4).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let i = ((y * lw + x) * 4) as usize;
                label[i].abs_diff(accent[0]) < 24
                    && label[i + 1].abs_diff(accent[1]) < 24
                    && label[i + 2].abs_diff(accent[2]) < 24
            })
            .count();
        assert!(icon_pixels > 50, "expected icon pixels, got {icon_pixels}");
    }
}
