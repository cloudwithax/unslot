mod common;

use common::{app_playing_in, tmp_root_with_carts};
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_store::{BezelPick, Platform, Shader, StateRing};
use slot_ui::{
    Draw, QuickMenuFaces, QuickRow, QuickValue, TexId, HINT_EDGE, MOUTH_H, OUT_H, OUT_W,
};
use tempfile::TempDir;

fn playing() -> (TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let a = app_playing_in(d.path(), "Emerald");
    assert!(
        matches!(a.phase(), Phase::Playing { .. }),
        "{:?}",
        a.phase()
    );
    (d, a)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn go_to(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    let path: &[QuickRow] = match row.page() {
        p if p == QuickRow::PLAY => &[],
        p if p == QuickRow::SETTINGS => &[QuickRow::Settings],
        p if p == QuickRow::PLAY_SCREEN => &[QuickRow::Settings, QuickRow::PlayScreen],
        _ => &[QuickRow::Settings, QuickRow::PlayGameplay],
    };
    for step in path.iter().copied().chain([row]) {
        for _ in 0..12 {
            if a.in_game_menu() == Some(step) {
                break;
            }
            press(a, Btn::Down);
        }
        assert_eq!(a.in_game_menu(), Some(step), "never reached {step:?}");
        if step != row {
            press(a, Btn::A);
        }
    }
}

#[test]
fn a_tap_of_menu_in_game_opens_on_resume_over_the_running_cart() {
    let (_d, mut a) = playing();
    a.apply(Action::QuickMenu);
    assert_eq!(a.in_game_menu(), Some(QuickRow::Resume));
    assert!(matches!(a.phase(), Phase::Playing { cart } if cart == "Emerald"));
    assert_eq!(a.quick_menu(), None);
}

#[test]
fn resume_and_b_each_close_it_back_into_the_game() {
    for close in [Btn::A, Btn::B] {
        let (_d, mut a) = playing();
        a.apply(Action::QuickMenu);
        press(&mut a, close);
        assert_eq!(a.in_game_menu(), None, "{close:?}");
        assert!(matches!(a.phase(), Phase::Playing { .. }));
    }
}

#[test]
fn a_tap_of_menu_closes_it_from_any_page() {
    let (_d, mut a) = playing();
    go_to(&mut a, QuickRow::Rumble);
    a.apply(Action::QuickMenu);
    assert_eq!(a.in_game_menu(), None);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
}

#[test]
fn b_climbs_the_in_game_pages_and_never_the_shelf_ones() {
    let (_d, mut a) = playing();
    go_to(&mut a, QuickRow::Rumble);
    press(&mut a, Btn::B);
    assert_eq!(a.in_game_menu(), Some(QuickRow::PlayGameplay));
    press(&mut a, Btn::B);
    assert_eq!(a.in_game_menu(), Some(QuickRow::Settings));
    press(&mut a, Btn::B);
    assert_eq!(a.in_game_menu(), None);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
}

#[test]
fn screen_shows_the_palette_only_when_palettes_are_live() {
    let (_d, mut a) = playing();
    assert_eq!(
        a.in_game_hidden(),
        &[
            QuickRow::ShaderParams,
            QuickRow::Palette,
            QuickRow::Bezel,
            QuickRow::Scale,
            QuickRow::Stretch,
            QuickRow::SaveBackups,
            QuickRow::Disc,
            QuickRow::Cheats,
            QuickRow::PlayCast
        ]
    );
    a.set_palette_live(true);
    assert_eq!(
        a.in_game_hidden(),
        &[
            QuickRow::ShaderParams,
            QuickRow::Bezel,
            QuickRow::Scale,
            QuickRow::Stretch,
            QuickRow::SaveBackups,
            QuickRow::Disc,
            QuickRow::Cheats,
            QuickRow::PlayCast
        ]
    );
}

#[test]
fn a_game_on_one_disc_has_no_disc_row_and_one_on_several_swaps_them_round() {
    let (_d, mut a) = playing();
    a.set_disks(1, 0);
    assert!(a.in_game_hidden().contains(&QuickRow::Disc));
    assert!(
        a.hidden_rows().contains(&QuickRow::Disc),
        "the carousel menu offered a disc swap with no game in"
    );

    a.set_disks(3, 0);
    assert!(!a.in_game_hidden().contains(&QuickRow::Disc));
    assert_eq!(a.quick_value(QuickRow::Disc), QuickValue::disc(0));
    assert_eq!(a.take_disc(), None, "nothing was asked for yet");
}

#[test]
fn shader_edits_the_running_platforms_shader() {
    let (_d, mut a) = playing();
    let before = a.screen_shader();
    go_to(&mut a, QuickRow::Shader);
    press(&mut a, Btn::Right);
    assert_ne!(a.screen_shader(), before);
    assert_ne!(a.screen_shader(), Shader::Off);
    assert_eq!(
        a.quick_value(QuickRow::Shader),
        a.quick_value(QuickRow::ShaderOf(Platform::Gba))
    );
}

#[test]
fn colour_correction_toggles_the_running_platform_and_asks_the_core() {
    let (_d, mut a) = playing();
    let before = a.colour_correction();
    go_to(&mut a, QuickRow::ColourCorrection);
    press(&mut a, Btn::Right);
    assert_eq!(a.colour_correction(), !before);
    assert_eq!(a.take_colour_correction(), Some(!before));
}

#[test]
fn palette_steps_the_palette_and_asks_the_core() {
    let (_d, mut a) = playing();
    a.set_palette_live(true);
    let before = a.gb_palette_label();
    go_to(&mut a, QuickRow::Palette);
    press(&mut a, Btn::Right);
    assert_ne!(a.gb_palette_label(), before);
    assert!(a.take_gb_palette().is_some());
}

#[test]
fn states_with_nothing_saved_is_refused_and_the_menu_stays() {
    let (_d, mut a) = playing();
    go_to(&mut a, QuickRow::States);
    press(&mut a, Btn::A);
    assert_eq!(a.in_game_menu(), Some(QuickRow::States));
    assert!(matches!(a.phase(), Phase::Playing { .. }));
}

#[test]
fn states_opens_the_switcher_and_b_comes_back_to_the_menu() {
    let (_d, mut a) = playing();
    a.apply(Action::SaveState);
    go_to(&mut a, QuickRow::States);
    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::Polaroids { .. }));
    press(&mut a, Btn::B);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert_eq!(a.in_game_menu(), Some(QuickRow::States));
}

#[test]
fn loading_from_states_lands_in_the_game_with_no_menu() {
    let (_d, mut a) = playing();
    a.apply(Action::SaveState);
    go_to(&mut a, QuickRow::States);
    press(&mut a, Btn::A);
    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert_eq!(a.in_game_menu(), None);
}

#[test]
fn a_double_tap_inside_the_menu_opens_states() {
    let (_d, mut a) = playing();
    a.apply(Action::SaveState);
    a.apply(Action::QuickMenu);
    a.apply(Action::Polaroids);
    assert!(matches!(a.phase(), Phase::Polaroids { .. }));
}

#[test]
fn a_double_tap_in_game_opens_the_switcher_and_b_goes_back_to_the_game() {
    let (_d, mut a) = playing();
    a.apply(Action::SaveState);
    a.apply(Action::QuickMenu);
    a.apply(Action::Polaroids);
    assert!(matches!(a.phase(), Phase::Polaroids { .. }));
    press(&mut a, Btn::B);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert_eq!(a.in_game_menu(), None);
}

#[test]
fn a_refused_double_tap_in_game_leaves_the_game_playing() {
    let (_d, mut a) = playing();
    a.apply(Action::QuickMenu);
    a.apply(Action::Polaroids);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert_eq!(a.in_game_menu(), None);
}

#[test]
fn a_double_tap_inside_the_menu_comes_back_to_the_menu() {
    let (_d, mut a) = playing();
    a.apply(Action::SaveState);
    go_to(&mut a, QuickRow::Settings);
    a.apply(Action::QuickMenu);
    a.apply(Action::Polaroids);
    assert!(matches!(a.phase(), Phase::Polaroids { .. }));
    press(&mut a, Btn::B);
    assert_eq!(a.in_game_menu(), Some(QuickRow::States));
}

#[test]
fn dozing_in_states_wakes_back_to_the_menu_and_forgets_it_after() {
    let (_d, mut a) = playing();
    a.apply(Action::SaveState);
    go_to(&mut a, QuickRow::States);
    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::Polaroids { .. }));
    a.apply(Action::PowerTap);
    assert!(matches!(a.phase(), Phase::Doze { .. }));
    a.apply(Action::PowerTap);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert_eq!(a.in_game_menu(), Some(QuickRow::States));
    press(&mut a, Btn::B);
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    a.apply(Action::QuickMenu);
    a.apply(Action::Polaroids);
    press(&mut a, Btn::B);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert_eq!(a.in_game_menu(), None);
}

#[test]
fn the_menu_waits_for_the_screen_to_finish_powering_on() {
    let (_d, mut a) = playing();
    a.apply(Action::QuickMenu);
    a.apply(Action::PowerTap);
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    a.apply(Action::PowerTap);
    a.update(1.0 / 60.0);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    assert_eq!(a.in_game_menu(), Some(QuickRow::Resume));
    assert!(a.screen_power() < 1.0, "the screen was already fully on");
    let mut out = Vec::new();
    a.draw(&mut out);
    let scrim = out.iter().any(
        |d| matches!(d, slot_ui::Draw::Rect { colour, .. } if (colour[3] - 0.65).abs() < 0.001),
    );
    assert!(
        !scrim,
        "the menu drew over the slot while the screen powered on"
    );
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    let mut out = Vec::new();
    a.draw(&mut out);
    assert!(out.iter().any(|d| {
        matches!(d, slot_ui::Draw::Rect { colour, .. } if (colour[3] - 0.65).abs() < 0.001)
    }));
}

#[test]
fn exit_game_ejects_like_holding_menu() {
    let (_d, mut a) = playing();
    go_to(&mut a, QuickRow::ExitGame);
    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::Ejecting { .. }));
    assert_eq!(a.in_game_menu(), None);
}

#[test]
fn holding_menu_with_the_menu_open_ejects_and_drops_it() {
    let (_d, mut a) = playing();
    a.apply(Action::QuickMenu);
    a.apply(Action::Eject);
    assert!(matches!(a.phase(), Phase::Ejecting { .. }));
    assert_eq!(a.in_game_menu(), None);
}

#[test]
fn play_chords_do_nothing_while_the_menu_is_open() {
    let (d, mut a) = playing();
    let shader = a.screen_shader();
    let colour = a.colour_correction();
    a.apply(Action::QuickMenu);
    a.apply(Action::SaveState);
    a.apply(Action::ShaderNext);
    a.apply(Action::ColourCorrectionToggle);
    assert_eq!(a.screen_shader(), shader);
    assert_eq!(a.colour_correction(), colour);
    let ring = StateRing::new(d.path(), Platform::Gba, a.core(), "Emerald");
    assert!(ring.list().unwrap_or_default().is_empty());
    assert_eq!(a.in_game_menu(), Some(QuickRow::Resume));
}

#[test]
fn the_shelf_menu_still_opens_from_the_shelf() {
    let (_d, mut a) = playing();
    a.apply(Action::Eject);
    for _ in 0..240 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    a.apply(Action::QuickMenu);
    assert_eq!(a.quick_menu(), Some(QuickRow::MAIN[0]));
    assert_eq!(a.in_game_menu(), None);
}

#[test]
fn exit_game_is_not_offered_with_only_one_cart() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply(Action::QuickMenu);
    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(a.in_game_menu().expect("the menu closed"));
        press(&mut a, Btn::Down);
    }
    assert_eq!(
        seen,
        [
            QuickRow::Resume,
            QuickRow::States,
            QuickRow::Settings,
            QuickRow::Resume
        ]
    );
    assert!(a.in_game_hidden().contains(&QuickRow::ExitGame));
}

#[test]
fn exit_game_is_offered_with_two_carts() {
    let (_d, a) = playing();
    assert!(!a.in_game_hidden().contains(&QuickRow::ExitGame));
}

const CART: TexId = TexId::from_raw(77);
const OUT_H_F: f32 = slot_ui::OUT_H as f32;

fn paint_carts(a: &mut App) {
    for shelf in 0..6 {
        for index in 0..8 {
            a.set_cart_face(shelf, index, CART);
        }
    }
}

fn frames(a: &mut App, n: u32) {
    for _ in 0..n {
        a.update(1.0 / 60.0);
    }
}

fn cart_y(a: &App) -> f32 {
    let mut out = Vec::new();
    a.draw(&mut out);
    out.iter()
        .filter_map(|d| match *d {
            Draw::Tex { y, tex, .. } if tex == CART => Some(y),
            _ => None,
        })
        .fold(None, |best, y| Some(best.map_or(y, |b: f32| b.max(y))))
        .expect("the seated cart is not drawn")
}

fn legend_at(a: &App, id: usize) -> (f32, f32, f32) {
    let mut out = Vec::new();
    a.draw(&mut out);
    out.iter()
        .find_map(|d| match *d {
            Draw::Tex { x, y, w, tex, .. } if tex == TexId::from_raw(id) => Some((x, y, w)),
            _ => None,
        })
        .unwrap_or_else(|| panic!("legend {id} is not drawn"))
}

fn quick_menu_faces(a: &mut App) {
    let id = TexId::from_raw;
    a.set_quick_menu_faces(QuickMenuFaces {
        labels: (0..QuickRow::ALL.len())
            .map(|i| [(id(100 + i), 80, 40), (id(130 + i), 80, 40)])
            .collect(),
        pointer: (id(700), 16, 40),
        values: Vec::new(),
        carets: [(id(300), 10, 40), (id(301), 10, 40)],
        legend: [
            (id(400), 70),
            (id(401), 110),
            (id(402), 80),
            (id(403), 90),
            (id(404), 85),
            (id(405), 75),
            (id(406), 75),
        ],
        legend_light: [
            (id(400), 70),
            (id(401), 110),
            (id(402), 80),
            (id(403), 90),
            (id(404), 85),
            (id(405), 75),
            (id(406), 75),
        ],
    });
}

#[test]
fn the_pause_menu_slides_the_carousel_footer_up_and_back_down() {
    let (_d, mut a) = playing();
    paint_carts(&mut a);
    a.apply(Action::QuickMenu);
    frames(&mut a, 14);
    let rising = cart_y(&a);
    frames(&mut a, 20);
    let open = cart_y(&a);
    assert!(
        open < rising - 20.0,
        "the footer did not rise: {rising} -> {open}"
    );
    assert!(
        open >= OUT_H_F - MOUTH_H - 1.0,
        "the cart stands above the footer at {open}"
    );
    a.apply(Action::QuickMenu);
    frames(&mut a, 6);
    let falling = cart_y(&a);
    assert!(
        falling > open + 8.0,
        "closing the menu left the footer at {falling}, open was {open}"
    );
    frames(&mut a, 20);
    let mut out = Vec::new();
    a.draw(&mut out);
    assert!(
        !out.iter()
            .any(|d| matches!(*d, Draw::Tex { tex, .. } if tex == CART)),
        "the footer stayed up after the menu closed"
    );
}

#[test]
fn pause_legends_sit_on_the_link_line_at_either_end() {
    let (_d, mut a) = playing();
    quick_menu_faces(&mut a);
    a.apply(Action::QuickMenu);
    frames(&mut a, 30);
    let (lx, ly, _) = legend_at(&a, 403);
    let (rx, ry, rw) = legend_at(&a, 402);
    let footer = OUT_H as f32 - MOUTH_H;
    assert_eq!(ly, footer, "Resume does not fill the footer");
    assert_eq!(ry, footer, "Open does not fill the footer");
    assert!(lx.abs() < 1.0, "Resume is not on the left: {lx}");
    let right = rx + rw - HINT_EDGE as f32;
    assert!(
        (right - OUT_W as f32).abs() < 1.0,
        "Open is not on the right: {right}"
    );
    assert!(legend_missing(&a, 400), "Back is drawn beside Resume");
}

fn legend_missing(a: &App, id: usize) -> bool {
    let mut out = Vec::new();
    a.draw(&mut out);
    !out.iter()
        .any(|d| matches!(*d, Draw::Tex { tex, .. } if tex == TexId::from_raw(id)))
}

#[test]
fn a_value_row_puts_change_on_the_right_of_the_footer() {
    let (_d, mut a) = playing();
    quick_menu_faces(&mut a);
    go_to(&mut a, QuickRow::Shader);
    frames(&mut a, 30);
    let (lx, ly, _) = legend_at(&a, 400);
    let (rx, ry, rw) = legend_at(&a, 401);
    assert_eq!((ly, ry), (OUT_H as f32 - MOUTH_H, OUT_H as f32 - MOUTH_H));
    assert!(lx.abs() < 1.0, "Back is not on the left: {lx}");
    let right = rx + rw - HINT_EDGE as f32;
    assert!(
        (right - OUT_W as f32).abs() < 1.0,
        "Change is not on the right: {right}"
    );
    assert!(
        legend_missing(&a, 403),
        "Resume stayed up off the play page"
    );
}

#[test]
fn closing_the_game_from_the_menu_keeps_the_footer_still_above_the_scaling_picture() {
    let (_d, mut a) = playing();
    paint_carts(&mut a);
    assert_eq!(a.screen_footer(), 0.0);
    a.apply(Action::QuickMenu);
    frames(&mut a, 34);
    a.apply(Action::Eject);
    let mut seen = 0.0;
    let mut y: Option<f32> = None;
    for _ in 0..40 {
        if a.screen_power() == 0.0 {
            break;
        }
        assert_eq!(a.screen_footer(), MOUTH_H);
        let at = cart_y(&a);
        if let Some(prev) = y {
            assert!(
                (at - prev).abs() < 0.5,
                "the footer moved from {prev} to {at} while the picture scaled"
            );
        }
        y = Some(at);
        seen = a.screen_power();
        a.update(1.0 / 60.0);
    }
    assert!(
        seen < 1.0 && seen > 0.0,
        "the picture never scaled, last {seen}"
    );
    let parked = y.expect("no footer during the close");
    assert!(
        parked >= OUT_H_F - MOUTH_H - 1.0,
        "the cart left the carousel footer at {parked}"
    );
}

#[test]
fn a_hotkey_eject_slides_the_footer_up_while_the_picture_closes() {
    let (_d, mut a) = playing();
    paint_carts(&mut a);
    a.apply(Action::Eject);
    let mut seen = Vec::new();
    for _ in 0..40 {
        a.update(1.0 / 60.0);
        if a.screen_power() == 0.0 {
            break;
        }
        seen.push(a.screen_footer());
    }
    assert!(
        seen.len() > 2,
        "the picture closed in {} frames",
        seen.len()
    );
    assert!(
        seen[0] < MOUTH_H / 2.0,
        "the footer jumped up to {} on the first frame",
        seen[0]
    );
    assert!(
        seen.windows(2).all(|w| w[1] >= w[0]),
        "the footer did not rise steadily: {seen:?}"
    );
    let last = *seen.last().unwrap();
    assert!(
        last > MOUTH_H * 0.8,
        "the footer was only at {last} when the picture went"
    );
}

#[test]
fn a_one_disc_game_steps_over_the_disc_and_several_swap_on_it() {
    let (_d, mut a) = playing();
    a.set_disks(1, 0);
    go_to(&mut a, QuickRow::PlayGameplay);
    press(&mut a, Btn::A);
    assert_eq!(a.in_game_menu(), Some(QuickRow::EjectSave));
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    assert_eq!(
        a.in_game_menu(),
        Some(QuickRow::FastForward),
        "a one-disc game stopped on the hidden disc row"
    );

    let (_d, mut a) = playing();
    a.set_disks(2, 0);
    go_to(&mut a, QuickRow::Disc);
    press(&mut a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::Disc), QuickValue::disc(1));
    assert_eq!(a.take_disc(), Some(1), "the swap never reached the core");
    press(&mut a, Btn::Right);
    assert_eq!(
        a.take_disc(),
        Some(0),
        "the last disc did not wrap to the first"
    );
    press(&mut a, Btn::Left);
    assert_eq!(a.take_disc(), Some(1), "left did not step back");
}

#[test]
fn a_shipped_bezel_for_the_panel_gives_any_system_a_bezel_to_pick() {
    let (d, mut a) = playing();
    a.set_panel((720, 720));
    let shipped = d.path().join("System/overlays/720x720/GBA");
    std::fs::create_dir_all(&shipped).unwrap();
    std::fs::write(shipped.join("Game Boy Advance.png"), b"").unwrap();
    assert!(!a.in_game_hidden().contains(&QuickRow::Bezel));
    assert!(!a.hidden_rows().contains(&QuickRow::BezelOf(Platform::Gba)));

    go_to(&mut a, QuickRow::Bezel);
    press(&mut a, Btn::Right);
    assert_eq!(
        a.resolved_bezel(Platform::Gba),
        BezelPick::File("Game Boy Advance.png".into())
    );
    assert!(!a.overlay_shown(), "shown before the compositor held it");
    a.set_game_overlay(true);
    assert!(a.overlay_shown());
    let [x, y, w, h] = a.source_rect();
    assert_eq!(
        (x, y, w, h),
        (0.0, 0.0, 1.0, 1.0),
        "the Advance's picture is all its canvas"
    );

    // Another panel has none of its size for the Advance, so the pick falls back to none.
    a.set_panel((720, 480));
    assert_eq!(a.resolved_bezel(Platform::Gba), BezelPick::None);
    assert!(a.in_game_hidden().contains(&QuickRow::Bezel));
}

/// Closing the menu is one motion: the panel stays on the screen while its strip slides away,
/// and only leaves once the strip has gone.
#[test]
fn the_panel_and_its_strip_leave_together() {
    let (_d, mut a) = playing();
    a.apply(Action::QuickMenu);
    a.update(0.3);
    assert_eq!(a.in_game_menu_panel(), Some(QuickRow::Resume));
    assert!(a.menu_strip() >= 0.99, "the strip did not slide in");

    press(&mut a, Btn::B);
    assert_eq!(a.in_game_menu(), None);
    let mut last = a.menu_strip();
    let mut steps = 0;
    for _ in 0..60 {
        a.update(1.0 / 60.0);
        let now = a.menu_strip();
        assert!(
            now <= last + 0.001,
            "the strip went back up, from {last} to {now}"
        );
        if now <= 0.0 {
            assert_eq!(
                a.in_game_menu_panel(),
                None,
                "the panel is still up with the strip gone"
            );
            break;
        }
        assert!(
            a.in_game_menu_panel().is_some(),
            "the panel left before its strip did, at {now}"
        );
        last = now;
        steps += 1;
    }
    assert!(steps > 2, "the strip did not slide out at all");
}
