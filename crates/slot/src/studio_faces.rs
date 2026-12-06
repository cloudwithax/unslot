//! Off-thread live cart preview and color-swatch atlas builder for Cart Studio.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use slot_store::Cart;
use slot_ui::{
    cart_backing, cart_face, cart_face_with, cart_interior, contain, gb_shell_of,
    generated_label_colored, label_size, pale_for, scraped_label_with_ground, shell_for,
    shell_presets, shows_interior, CartFace, Finish,
};

use crate::scrape::StudioArt;
use crate::studio::LabelKind;

pub struct PreviewJob {
    pub gen: u64,
    pub cart: Cart,
    pub using_render: bool,
    pub wearing: LabelKind,
    pub ground: [u8; 3],
    pub art: StudioArt,
    pub existing_render: Option<std::path::PathBuf>,
}

pub struct StudioFaces {
    pub gen: u64,
    pub face: CartFace,
    pub under: Option<[CartFace; 2]>,
}

pub struct ChipAtlas {
    pub rgba: Vec<u8>,
    pub w: u32,
    pub h: u32,
    pub cell: u32,
    pub cols: u32,
}

enum WorkerMsg {
    Preview(PreviewJob),
    Chips {
        cart: Cart,
        current_shell: [u8; 3],
        current_label: [u8; 3],
    },
}

pub enum WorkerOut {
    Preview(StudioFaces),
    Chips(ChipAtlas),
}

pub struct StudioWorker {
    tx: Sender<WorkerMsg>,
    rx: Receiver<WorkerOut>,
}

impl StudioWorker {
    pub fn spawn() -> Self {
        let (tx, inbox) = mpsc::channel::<WorkerMsg>();
        let (outbox, rx) = mpsc::channel::<WorkerOut>();
        let _ = thread::Builder::new()
            .name("slot-studio".into())
            .spawn(move || {
                while let Ok(msg) = inbox.recv() {
                    let mut latest_preview: Option<PreviewJob> = None;
                    let mut latest_chips = None;
                    match msg {
                        WorkerMsg::Preview(j) => latest_preview = Some(j),
                        WorkerMsg::Chips {
                            cart,
                            current_shell,
                            current_label,
                        } => latest_chips = Some((cart, current_shell, current_label)),
                    }
                    // Coalesce rapid cursor/RGB moves to only the newest job.
                    while let Ok(next) = inbox.try_recv() {
                        match next {
                            WorkerMsg::Preview(j) => latest_preview = Some(j),
                            WorkerMsg::Chips {
                                cart,
                                current_shell,
                                current_label,
                            } => latest_chips = Some((cart, current_shell, current_label)),
                        }
                    }
                    if let Some((cart, cur_s, cur_l)) = latest_chips {
                        let atlas = build_chip_atlas(&cart, cur_s, cur_l);
                        if outbox.send(WorkerOut::Chips(atlas)).is_err() {
                            return;
                        }
                    }
                    if let Some(job) = latest_preview {
                        let built = build_preview(&job);
                        if outbox.send(WorkerOut::Preview(built)).is_err() {
                            return;
                        }
                    }
                }
            });
        StudioWorker { tx, rx }
    }

    pub fn preview(&self, job: PreviewJob) {
        let _ = self.tx.send(WorkerMsg::Preview(job));
    }

    pub fn chips(&self, cart: Cart, current_shell: [u8; 3], current_label: [u8; 3]) {
        let _ = self.tx.send(WorkerMsg::Chips {
            cart,
            current_shell,
            current_label,
        });
    }

    pub fn poll(&self) -> Vec<WorkerOut> {
        let mut out = Vec::new();
        while let Ok(msg) = self.rx.try_recv() {
            out.push(msg);
        }
        out
    }
}

fn build_preview(job: &PreviewJob) -> StudioFaces {
    if job.using_render {
        // ScreenScraper cutout render (either freshly fetched bytes or on-disk Renders/<stem>.png).
        if let Some(bytes) = job.art.render.as_deref() {
            if let Some((_, rw, rh)) = slot_ui::decode_picture(bytes) {
                let scale = (slot_ui::CART_W as f32 / rw.max(1) as f32)
                    .min(slot_ui::GB_CART_H as f32 / rh.max(1) as f32);
                let w = ((rw as f32 * scale).round() as u32).clamp(1, slot_ui::CART_W);
                let h = ((rh as f32 * scale).round() as u32).clamp(1, slot_ui::GB_CART_H);
                if let Some(rgba) = contain_bytes(bytes, w, h) {
                    return StudioFaces {
                        gen: job.gen,
                        face: CartFace { rgba, w, h },
                        under: None,
                    };
                }
            }
        }
        if let Some(path) = job.existing_render.as_deref() {
            let (w, h) = slot_ui::face_size(&job.cart);
            if let Some(rgba) = contain(path, w, h) {
                return StudioFaces {
                    gen: job.gen,
                    face: CartFace { rgba, w, h },
                    under: None,
                };
            }
        }
        return StudioFaces {
            gen: job.gen,
            face: cart_face(&job.cart),
            under: None,
        };
    }

    let (lw, lh) = label_size(&job.cart);
    let label_rgba = match job.wearing {
        LabelKind::Existing => {
            if let (Some(logo), true) = (
                job.art.logo.as_deref(),
                job.cart
                    .label
                    .as_deref()
                    .and_then(slot_ui::label_tag)
                    .is_some_and(|t| matches!(t, slot_ui::LabelTag::Logo(_))),
            ) {
                scraped_label_with_ground(logo, job.ground, lw, lh)
                    .and_then(|png| cover_png(&png, lw, lh))
            } else if job
                .cart
                .label
                .as_deref()
                .and_then(slot_ui::label_tag)
                .is_some_and(|t| matches!(t, slot_ui::LabelTag::Text(_)))
            {
                Some(generated_label_colored(&job.cart, job.ground))
            } else {
                job.cart
                    .label
                    .as_deref()
                    .and_then(|p| slot_ui::cover(p, lw, lh))
            }
        }
        LabelKind::Real => job
            .art
            .real
            .as_deref()
            .and_then(|png| cover_png(png, lw, lh)),
        LabelKind::Logo => job
            .art
            .logo
            .as_deref()
            .and_then(|logo| scraped_label_with_ground(logo, job.ground, lw, lh))
            .or_else(|| job.art.logo_label.clone())
            .and_then(|png| cover_png(&png, lw, lh)),
        LabelKind::BoxArt => job
            .art
            .box_label
            .as_deref()
            .and_then(|png| cover_png(png, lw, lh)),
        LabelKind::Text => Some(generated_label_colored(&job.cart, job.ground)),
    };

    let face = cart_face_with(&job.cart, label_rgba);
    let under = shows_interior(&job.cart).then(|| {
        [
            cart_interior(&job.cart),
            cart_backing(gb_shell_of(&job.cart)),
        ]
    });
    StudioFaces {
        gen: job.gen,
        face,
        under,
    }
}

fn cover_png(bytes: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let tmp = std::env::temp_dir().join(format!(
        "slot-studio-cover-{}-{:?}.png",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&tmp, bytes).ok()?;
    let out = slot_ui::cover(&tmp, w, h);
    let _ = std::fs::remove_file(&tmp);
    out
}

fn contain_bytes(bytes: &[u8], w: u32, h: u32) -> Option<Vec<u8>> {
    let tmp = std::env::temp_dir().join(format!(
        "slot-studio-render-{}-{:?}.png",
        std::process::id(),
        std::thread::current().id()
    ));
    std::fs::write(&tmp, bytes).ok()?;
    let out = contain(&tmp, w, h);
    let _ = std::fs::remove_file(&tmp);
    out
}

/// Renders the 2-row circular swatch atlas:
/// - Row 0: Shell swatches (sampled from the cart's shell plastic for each preset + Current/Auto/Custom)
/// - Row 1: Label gradient swatches
fn build_chip_atlas(cart: &Cart, current_shell: [u8; 3], current_label: [u8; 3]) -> ChipAtlas {
    let presets = shell_presets();
    let cols = (presets.len() + 3) as u32;
    let cell = 48u32;
    let w = cols * cell;
    let h = 2 * cell;
    let mut rgba = vec![0u8; (w * h * 4) as usize];

    let mut plain = cart.clone();
    plain.shell = None;
    let auto_rgb = shell_for(&plain).colour;

    for (i, &(_, sh)) in presets.iter().enumerate() {
        stamp_shell_disc(&mut rgba, w, i as u32 * cell, 0, cell, sh.colour, sh.finish);
        stamp_gradient_disc(
            &mut rgba,
            w,
            i as u32 * cell,
            cell,
            cell,
            sh.colour,
            pale_for(sh.colour),
        );
    }

    // Tail cells: Current, Auto, Custom (rainbow wheel).
    let base = presets.len() as u32;
    stamp_solid_disc(&mut rgba, w, base * cell, 0, cell, current_shell);
    stamp_gradient_disc(
        &mut rgba,
        w,
        base * cell,
        cell,
        cell,
        current_label,
        pale_for(current_label),
    );

    stamp_auto_disc(&mut rgba, w, (base + 1) * cell, 0, cell, auto_rgb);
    stamp_auto_disc(
        &mut rgba,
        w,
        (base + 1) * cell,
        cell,
        cell,
        [0x48, 0x52, 0x5c],
    );

    stamp_rainbow_disc(&mut rgba, w, (base + 2) * cell, 0, cell);
    stamp_rainbow_disc(&mut rgba, w, (base + 2) * cell, cell, cell);

    ChipAtlas {
        rgba,
        w,
        h,
        cell,
        cols,
    }
}

fn disc_alpha(dx: f32, dy: f32, r: f32) -> f32 {
    let dist = (dx * dx + dy * dy).sqrt();
    (r + 0.7 - dist).clamp(0.0, 1.0)
}

fn stamp_shell_disc(
    dst: &mut [u8],
    atlas_w: u32,
    ox: u32,
    oy: u32,
    cell: u32,
    rgb: [u8; 3],
    finish: Finish,
) {
    let half = cell as f32 / 2.0;
    let r = half - 3.0;
    for y in 0..cell {
        for x in 0..cell {
            let dx = x as f32 + 0.5 - half;
            let dy = y as f32 + 0.5 - half;
            let dist = (dx * dx + dy * dy).sqrt();
            let a = (r + 0.7 - dist).clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            // Subtle molded-plastic dome shading + fine matte grain.
            let h = x
                .wrapping_mul(374_761_393)
                .wrapping_add(y.wrapping_mul(668_265_263))
                .wrapping_add(ox.wrapping_mul(224_682_251));
            let h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
            let noise = ((h >> 24) as f32 / 255.0 - 0.5) * 10.0;
            let shade = 1.0 + 0.14 * (-dx - dy) / (2.0 * r);
            let rim = if matches!(finish, Finish::Translucent) && dist > r - 3.5 {
                26.0
            } else {
                0.0
            };
            let mut px = [
                (rgb[0] as f32 * shade + noise + rim).clamp(0.0, 255.0) as u8,
                (rgb[1] as f32 * shade + noise + rim).clamp(0.0, 255.0) as u8,
                (rgb[2] as f32 * shade + noise + rim).clamp(0.0, 255.0) as u8,
            ];
            if matches!(finish, Finish::Glitter) && (h & 0x3f) == 0 {
                px = [
                    px[0].saturating_add(110),
                    px[1].saturating_add(110),
                    px[2].saturating_add(110),
                ];
            }
            let alpha = match finish {
                Finish::Translucent => (a * 218.0) as u8,
                _ => (a * 255.0) as u8,
            };
            let di = (((oy + y) * atlas_w + (ox + x)) * 4) as usize;
            dst[di..di + 4].copy_from_slice(&[px[0], px[1], px[2], alpha]);
        }
    }
}

fn stamp_solid_disc(dst: &mut [u8], atlas_w: u32, ox: u32, oy: u32, cell: u32, rgb: [u8; 3]) {
    let half = cell as f32 / 2.0;
    let r = half - 3.0;
    for y in 0..cell {
        for x in 0..cell {
            let a = disc_alpha(x as f32 + 0.5 - half, y as f32 + 0.5 - half, r);
            if a <= 0.0 {
                continue;
            }
            let di = (((oy + y) * atlas_w + (ox + x)) * 4) as usize;
            dst[di..di + 4].copy_from_slice(&[rgb[0], rgb[1], rgb[2], (a * 255.0) as u8]);
        }
    }
}

fn stamp_gradient_disc(
    dst: &mut [u8],
    atlas_w: u32,
    ox: u32,
    oy: u32,
    cell: u32,
    deep: [u8; 3],
    pale: [u8; 3],
) {
    let half = cell as f32 / 2.0;
    let r = half - 3.0;
    for y in 0..cell {
        for x in 0..cell {
            let a = disc_alpha(x as f32 + 0.5 - half, y as f32 + 0.5 - half, r);
            if a <= 0.0 {
                continue;
            }
            let t =
                ((x as f32 / cell as f32) * 0.7 + (y as f32 / cell as f32) * 0.3).clamp(0.0, 1.0);
            let mix = |c0: u8, c1: u8| ((c0 as f32 * (1.0 - t) + c1 as f32 * t).round()) as u8;
            let di = (((oy + y) * atlas_w + (ox + x)) * 4) as usize;
            dst[di..di + 4].copy_from_slice(&[
                mix(deep[0], pale[0]),
                mix(deep[1], pale[1]),
                mix(deep[2], pale[2]),
                (a * 255.0) as u8,
            ]);
        }
    }
}

fn stamp_auto_disc(dst: &mut [u8], atlas_w: u32, ox: u32, oy: u32, cell: u32, rgb: [u8; 3]) {
    let half = cell as f32 / 2.0;
    let r = half - 3.0;
    for y in 0..cell {
        for x in 0..cell {
            let dx = x as f32 + 0.5 - half;
            let dy = y as f32 + 0.5 - half;
            let dist = (dx * dx + dy * dy).sqrt();
            let a = (r + 0.7 - dist).clamp(0.0, 1.0);
            if a <= 0.0 {
                continue;
            }
            // Ring border to signify "Automatic"
            let px = if dist > r - 4.0 {
                [0xe8, 0xee, 0xf0]
            } else {
                rgb
            };
            let di = (((oy + y) * atlas_w + (ox + x)) * 4) as usize;
            dst[di..di + 4].copy_from_slice(&[px[0], px[1], px[2], (a * 255.0) as u8]);
        }
    }
}

fn stamp_rainbow_disc(dst: &mut [u8], atlas_w: u32, ox: u32, oy: u32, cell: u32) {
    let half = cell as f32 / 2.0;
    let r = half - 3.0;
    for y in 0..cell {
        for x in 0..cell {
            let dx = x as f32 + 0.5 - half;
            let dy = y as f32 + 0.5 - half;
            let a = disc_alpha(dx, dy, r);
            if a <= 0.0 {
                continue;
            }
            let plus = (dx.abs() < 2.0 && dy.abs() < 8.5) || (dy.abs() < 2.0 && dx.abs() < 8.5);
            let px = if plus {
                [255, 255, 255]
            } else {
                let deg = (dy.atan2(dx).to_degrees() + 360.0) % 360.0;
                hsv_rgb(deg, 0.78, 0.92)
            };
            let di = (((oy + y) * atlas_w + (ox + x)) * 4) as usize;
            dst[di..di + 4].copy_from_slice(&[px[0], px[1], px[2], (a * 255.0) as u8]);
        }
    }
}

fn hsv_rgb(h: f32, s: f32, v: f32) -> [u8; 3] {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h as u32) / 60 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    [
        ((r + m) * 255.0) as u8,
        ((g + m) * 255.0) as u8,
        ((b + m) * 255.0) as u8,
    ]
}
