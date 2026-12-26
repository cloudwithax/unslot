#![cfg(any(target_os = "macos", target_os = "linux"))]

mod common;

use std::sync::{Mutex, MutexGuard, PoisonError};

use slot::app::App;
use slot_gfx::{Compositor, HeadlessSurface, TexId, OUT_H, OUT_W};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Platform, SlotState};
use slot_ui::{cart_face, edge, housing, mould_shadow, opening, recess, Mould};
use tempfile::TempDir;

static GL: Mutex<()> = Mutex::new(());

fn compositor() -> Option<(MutexGuard<'static, ()>, HeadlessSurface, Compositor)> {
    let guard = GL.lock().unwrap_or_else(PoisonError::into_inner);
    let surface = HeadlessSurface::new().ok()?;
    let compositor = Compositor::new(&surface).ok()?;
    Some((guard, surface, compositor))
}

fn tex(c: &mut Compositor, w: u32, h: u32, rgba: &[u8]) -> TexId {
    c.create_texture(w, h, rgba)
}

fn upload_faces(app: &mut App, c: &mut Compositor) {
    let row: Vec<TexId> = app
        .carts()
        .map(|cart| {
            let f = cart_face(cart);
            tex(c, f.w, f.h, &f.rgba)
        })
        .collect();
    app.set_faces(row);
    for mould in Mould::ALL {
        let shadow = mould_shadow(mould);
        let shadow = tex(c, shadow.w, shadow.h, &shadow.rgba);
        app.set_cart_shadow(mould, shadow);
    }
}

fn shelf(d: &TempDir, c: &mut Compositor) -> App {
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..Default::default()
        },
    )
    .unwrap();
    let mut app = App::boot(d.path());
    upload_faces(&mut app, c);
    app
}

fn shot(app: &App, c: &mut Compositor, name: &str) -> Vec<u8> {
    let mut out = Vec::new();
    app.draw(&mut out);
    c.begin_frame(slot_gfx::Layout::Framed);
    c.draw_list(&out);
    let px = c.read_frame();
    if let Ok(dir) = std::env::var("SCRATCH_PNG_DIR") {
        let path = format!("{dir}/shelf-{name}.png");
        let file = std::fs::File::create(&path).expect("create png");
        let mut e = png::Encoder::new(std::io::BufWriter::new(file), OUT_W, OUT_H);
        e.set_color(png::ColorType::Rgba);
        e.set_depth(png::BitDepth::Eight);
        e.write_header()
            .expect("png header")
            .write_image_data(&px)
            .expect("png data");
        println!("wrote {path}");
    }
    px
}

fn let_it_hop(app: &mut App) {
    app.update(0.25);
}

#[test]
fn a_development_build_has_tape_along_the_footer() {
    let Some((_g, _s, mut c)) = compositor() else {
        eprintln!("no GL on this host, skipping");
        return;
    };
    let d = common::tmp_root_with_ws_carts(&["Gunpey", "Zzz"]);
    let mut app = shelf(&d, &mut c);
    let plain = shot(&app, &mut c, "release");
    let tape = slot_ui::dev_tape_face("DEV BUILD v2.22.0-dev.1");
    let id = tex(&mut c, tape.w, tape.h, &tape.rgba);
    app.set_dev_tape(id);
    let taped = shot(&app, &mut c, "dev");
    let above = ((OUT_H - tape.h) * OUT_W * 4) as usize;
    assert!(
        plain[..above] == taped[..above],
        "the tape is not only at the edge"
    );
    let row = &taped[above..above + (OUT_W * 4) as usize];
    let yellow = row.chunks(4).filter(|p| p[0] > 200 && p[2] < 80).count();
    let black = row.chunks(4).filter(|p| p[0] < 60).count();
    assert!(
        yellow > 200 && black > 100,
        "{yellow} yellow, {black} black"
    );
}

#[test]
fn start_draws_the_plain_shelf_on_a_system_with_one_core() {
    let Some((_g, _s, mut c)) = compositor() else {
        eprintln!("no GL on this host, skipping");
        return;
    };

    let d = common::tmp_root_with_ws_carts(&["Gunpey", "Zzz"]);
    let twin = common::tmp_root_with_ws_carts(&["Gunpey", "Zzz"]);
    let mut pressed = shelf(&d, &mut c);
    let mut untouched = shelf(&twin, &mut c);
    pressed.apply(Action::GbaDown(Btn::Start));
    let_it_hop(&mut pressed);
    let_it_hop(&mut untouched);
    let plain = shot(&untouched, &mut c, "ws-plain");
    let after = shot(&pressed, &mut c, "ws-after-start");
    assert!(
        after == plain,
        "START put something on screen over a WonderSwan cart"
    );

    let d = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    let twin = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    let mut pressed = shelf(&d, &mut c);
    let mut untouched = shelf(&twin, &mut c);
    pressed.apply(Action::GbaDown(Btn::Start));
    let_it_hop(&mut pressed);
    let_it_hop(&mut untouched);
    let plain = shot(&untouched, &mut c, "gba-plain");
    let after = shot(&pressed, &mut c, "gba-after-start");
    assert!(
        after != plain,
        "the core list opened and the panel showed the same shelf"
    );
}

#[test]
fn the_card_says_which_tetris_is_in_the_slot() {
    let Some((_g, _s, mut c)) = compositor() else {
        eprintln!("no GL on this host, skipping");
        return;
    };
    let d = common::tmp_root_with_carts(&["Tetris", "Emerald"]);
    common::write_gb_cart(&d, "Tetris", "TETRIS");

    let gba = resumed_shot(&d, &mut c, Some(Platform::Gba), "resume-gba");
    let gb = resumed_shot(&d, &mut c, Some(Platform::Gb), "resume-gb");
    let unstated = resumed_shot(&d, &mut c, None, "resume-unstated");

    let (top, bottom) = cartridge_rows(&gba).expect("no cartridge in the slot at all");
    assert_eq!(
        cartridge_rows(&gb),
        Some((top, bottom)),
        "the two cartridges are not seated at the same depth, so what follows would be \
         comparing different parts of them"
    );
    let row = (top + bottom) / 2;
    let (dark, pale) = (centre(&gba, row), centre(&gb, row));
    assert!(
        (0..3).all(|k| pale[k] as i32 - dark[k] as i32 > 40),
        "the card named the Game Boy shelf and the slot is holding {pale:?} where the Game Boy \
         Advance cartridge reads {dark:?}: the wrong cartridge came back"
    );

    assert!(
        unstated == gba,
        "a card with no cart_platform line did not resume the Game Boy Advance cartridge"
    );
}

fn resumed_shot(
    d: &TempDir,
    c: &mut Compositor,
    platform: Option<Platform>,
    name: &str,
) -> Vec<u8> {
    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Tetris".into()),
            cart_platform: platform,
            clock_set: true,
            ..Default::default()
        },
    )
    .unwrap();
    let mut app = App::boot(d.path());
    upload_faces(&mut app, c);
    shot(&app, c, name)
}

fn cartridge_rows(px: &[u8]) -> Option<(usize, usize)> {
    let flat = [[0.0, 0.0, 0.0, 1.0], housing(), opening(), edge(), recess()];
    let cart = |o: usize| {
        !flat
            .iter()
            .any(|f| (0..3).all(|k| px[o + k].abs_diff((f[k] * 255.0).round() as u8) <= 8))
    };
    let mut rows = (0..OUT_H as usize)
        .filter(|y| (0..OUT_W as usize).any(|x| cart((y * OUT_W as usize + x) * 4)));
    let first = rows.next()?;
    Some((first, rows.next_back().unwrap_or(first)))
}

fn centre(px: &[u8], row: usize) -> [u8; 3] {
    let o = (row * OUT_W as usize + (OUT_W / 2) as usize) * 4;
    [px[o], px[o + 1], px[o + 2]]
}
