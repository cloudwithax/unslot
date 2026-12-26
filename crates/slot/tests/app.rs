mod common;

use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use slot::app::{App, PageModel, Phase, EJECT_S, INSERT_S, SEATED_AT};
use slot::audio::Sfx;
use slot::emu::{EmuHandle, Speed};
use slot::session::Session;
use slot::video_mode::{video_mode_for, VideoMode, VIDEO_MODE_FILE};
use slot_gfx::WHOLE_TEXTURE;
use slot_input::{Action, Btn, RawEvent};
use slot_retro::ButtonMask;
use slot_store::{write_slot_state, Cart, Core, Platform, SlotState};
use slot_ui::{opening, Draw, Icon, TexId, CART_H, CART_W, OUT_H, OUT_W};

fn play(a: &mut App) {
    a.apply(Action::GbaDown(Btn::A));
    a.apply(Action::GbaUp(Btn::A));
}

fn app_with_carts(stems: &[&str]) -> App {
    App::new(
        stems
            .iter()
            .map(|stem| Cart {
                platform: Platform::Gba,
                stem: (*stem).to_string(),
                rom: format!("Games/GBA/{stem}.gba").into(),
                label: None,
                code: String::new(),
                shell: None,
                title: stem.to_uppercase(),
            })
            .collect(),
    )
}

fn is_mouth(d: &Draw) -> bool {
    match *d {
        Draw::Rect { colour, .. } => (0..3).all(|i| (colour[i] - opening()[i]).abs() < 0.001),
        _ => false,
    }
}

fn playing(stem: &str) -> App {
    let mut a = app_with_carts(&[stem, "Zzz"]);
    a.apply(Action::Insert);
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    a
}

#[test]
fn insert_waits_for_the_core_even_after_the_animation_floor() {
    let mut a = app_with_carts(&["Emerald"]);
    a.apply(Action::Insert);
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(
        matches!(a.phase(), Phase::Inserting { .. }),
        "advanced without the core"
    );
    a.on_core_ready();
    a.update(1.0 / 60.0);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
}

#[test]
fn insert_does_not_advance_before_the_animation_floor_even_if_the_core_is_instant() {
    let mut a = app_with_carts(&["Emerald"]);
    a.apply(Action::Insert);
    a.on_core_ready();
    a.update(1.0 / 60.0);
    assert!(matches!(a.phase(), Phase::Inserting { .. }));
}

#[test]
fn a_disc_spins_and_goes_dark_before_its_core_may_start() {
    let mut a = app_with_platforms(&[(Platform::Dreamcast, "Crazy Taxi 2")]);
    a.apply(Action::Insert);
    assert!(!a.may_spawn_core(), "the core started over the insert");
    for _ in 0..60 {
        a.update(1.0 / 60.0);
    }
    assert!(
        !a.may_spawn_core(),
        "the core may start before the disc has spun"
    );
    while !a.may_spawn_core() {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Inserting { .. }));
    a.on_core_ready();
    a.update(1.0 / 60.0);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
}

/// How black the frame has gone: a full-canvas black rectangle's alpha, or 0.
fn black_over(out: &[Draw]) -> f32 {
    out.iter()
        .filter_map(|d| match *d {
            Draw::Rect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                colour: [0.0, 0.0, 0.0, alpha],
            } if w >= OUT_W as f32 && h >= OUT_H as f32 => Some(alpha),
            _ => None,
        })
        .fold(0.0, f32::max)
}

#[test]
fn a_umd_spins_its_disc_in_a_still_caddy_and_goes_dark_before_ppsspp_may_start() {
    let mut a = app_with_platforms(&[(Platform::Psp, "Lumines"), (Platform::Psp, "Patapon")]);
    let face = TexId::from_raw(900);
    let (disc, shell) = (TexId::from_raw(901), TexId::from_raw(902));
    a.set_faces(vec![face, TexId::from_raw(903)]);
    a.set_spin_faces("Lumines".into(), disc, shell);
    a.apply(Action::Insert);
    assert!(!a.may_spawn_core(), "PPSSPP started over the insert");
    for _ in 0..60 {
        a.update(1.0 / 60.0);
    }
    assert!(
        !a.may_spawn_core(),
        "PPSSPP may start before the UMD has spun"
    );
    let out = frame(&a);
    let (under, _, turn) = turned_at(&out, disc).expect("the disc is not turning");
    assert!(turn > 0.0, "the disc is seated but still");
    assert!(turned_at(&out, shell).is_none(), "the caddy turned with it");
    let (over, _) = tex_at(&out, shell).expect("the caddy is not drawn");
    assert!(under < over, "the disc is drawn over its caddy");
    assert!(
        tex_at(&out, face).is_none() && turned_at(&out, face).is_none(),
        "the whole face is drawn over the split one"
    );
    assert_eq!(black_over(&out), 0.0, "the screen went dark mid-spin");

    while !a.may_spawn_core() {
        a.update(1.0 / 60.0);
    }
    assert!(
        black_over(&frame(&a)) > 0.99,
        "PPSSPP may start before the screen is black"
    );
    assert!(matches!(a.phase(), Phase::Inserting { .. }));
    a.on_core_ready();
    a.update(1.0 / 60.0);
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    a.update(1.0 / 60.0);
    let dark = black_over(&frame(&a));
    assert!(
        dark > 0.0 && dark < 1.0,
        "the game cut in rather than opening out of black: {dark}"
    );
}

#[test]
fn a_umd_whose_disc_is_not_split_yet_stays_still_rather_than_spin_its_caddy() {
    let mut a = app_with_platforms(&[(Platform::Psp, "Lumines"), (Platform::Psp, "Patapon")]);
    let face = TexId::from_raw(900);
    a.set_faces(vec![face, TexId::from_raw(903)]);
    a.set_spin_faces("Patapon".into(), TexId::from_raw(901), TexId::from_raw(902));
    a.apply(Action::Insert);
    for _ in 0..60 {
        a.update(1.0 / 60.0);
    }
    let out = frame(&a);
    assert!(turned_at(&out, face).is_none(), "the whole caddy spun");
    assert!(tex_at(&out, face).is_some(), "the UMD is not in the slot");
    assert!(
        !a.may_spawn_core(),
        "a still UMD let PPSSPP start before the dark"
    );
}

#[test]
fn a_bare_disc_still_turns_whole() {
    let mut a = app_with_platforms(&[
        (Platform::Dreamcast, "Crazy Taxi 2"),
        (Platform::Dreamcast, "Zzz"),
    ]);
    let face = TexId::from_raw(900);
    a.set_faces(vec![face, TexId::from_raw(903)]);
    a.set_spin_faces(
        "Crazy Taxi 2".into(),
        TexId::from_raw(901),
        TexId::from_raw(902),
    );
    a.apply(Action::Insert);
    for _ in 0..60 {
        a.update(1.0 / 60.0);
    }
    let out = frame(&a);
    let (_, _, turn) = turned_at(&out, face).expect("the disc is not turning");
    assert!(turn > 0.0);
    assert!(turned_at(&out, TexId::from_raw(901)).is_none());
}

#[test]
fn a_cart_may_start_its_core_as_it_goes_in() {
    let mut a = app_with_carts(&["Emerald"]);
    a.apply(Action::Insert);
    assert!(a.may_spawn_core());
}

fn seconds_until(a: &mut App, done: fn(&App) -> bool) -> f32 {
    let mut t = 0.0;
    while !done(a) && t < 5.0 {
        a.update(1.0 / 60.0);
        t += 1.0 / 60.0;
    }
    t
}

#[test]
fn the_insert_reads_as_a_push_and_the_eject_takes_the_same_time() {
    let mut a = app_with_carts(&["Emerald", "Zzz"]);
    a.apply(Action::Insert);
    a.on_core_ready();
    let insert = seconds_until(&mut a, |a| matches!(a.phase(), Phase::Playing { .. }));
    a.apply(Action::Eject);
    let eject = seconds_until(&mut a, |a| matches!(a.phase(), Phase::Shelf));
    assert!(insert >= 0.4, "insert is {insert}s, still a wipe");
    assert!(
        eject > EJECT_S,
        "the eject is {eject}s, so the cart moved before the picture was out"
    );
}

#[test]
fn the_game_does_not_appear_the_instant_the_cart_seats() {
    let mut a = app_with_carts(&["Emerald"]);
    a.apply(Action::Insert);
    a.on_core_ready();
    while a.seat() < 1.0 {
        a.update(1.0 / 60.0);
    }
    assert!(
        matches!(a.phase(), Phase::Inserting { .. }),
        "revealed on the same frame it seated"
    );
    let beat = ((INSERT_S - SEATED_AT) * 60.0).ceil() as u32 + 1;
    for _ in 0..beat {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Playing { .. }));
}

#[test]
fn the_game_does_not_draw_during_the_insert() {
    let d = common::tmp_root_with_real_carts(&["Emerald", "Fusion"]);
    common::clocked(d.path());
    let mut s = Session::boot(d.path().to_path_buf());
    s.feed([RawEvent::Down(Btn::A), RawEvent::Up(Btn::A)], 16);
    for i in 0..120 {
        s.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
        if matches!(s.app().phase(), Phase::Inserting { .. }) {
            assert!(
                !s.game_visible(),
                "frame {i}: the game is playing behind the cart"
            );
        }
    }
    assert!(
        s.game_visible(),
        "the core never published, so the insert proved nothing"
    );
}

#[test]
fn the_reveal_waits_for_the_power_on_to_finish() {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let mut a = App::boot(d.path());
    a.apply(Action::Insert);
    a.on_core_ready();
    while a.seat() < 1.0 {
        a.update(1.0 / 60.0);
    }
    assert!(
        a.screen_power() < 1.0,
        "the screen was already on when the cart landed"
    );
    for _ in 0..20 {
        a.update(1.0 / 60.0);
    }
    assert!((a.screen_power() - 1.0).abs() < 0.01);
}

#[test]
fn the_cart_sounds_when_it_reaches_the_slot_and_not_when_it_starts_moving() {
    let mut a = app_with_carts(&["Emerald", "Zzz"]);
    a.apply(Action::Insert);
    a.update(1.0 / 60.0);
    assert_eq!(a.take_sfx(), None, "it sounded before it touched anything");
    let mut heard = None;
    while a.seat() < 1.0 && heard.is_none() {
        a.update(1.0 / 60.0);
        heard = a.take_sfx();
    }
    assert_eq!(heard, Some(Sfx::Insert));
}

#[test]
fn a_resumed_cart_makes_no_sound() {
    let d = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Emerald".into()),
            clock_set: true,
            utc_offset_min: 0,
            ..Default::default()
        },
    )
    .unwrap();
    let mut a = App::boot(d.path());
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert_eq!(a.take_sfx(), None);
}

#[test]
fn the_cart_sounds_as_it_comes_free_and_not_before_the_screen_is_out() {
    let mut a = playing("Emerald");
    a.take_sfx();
    a.apply(Action::Eject);
    assert_eq!(a.take_sfx(), None, "it sounded over a live picture");
    let mut heard = None;
    for _ in 0..120 {
        a.update(1.0 / 60.0);
        if let Some(s) = a.take_sfx() {
            heard = Some(s);
            break;
        }
    }
    assert_eq!(heard, Some(Sfx::Eject));
    assert_eq!(a.screen_power(), 0.0, "the picture was still going out");
}

#[test]
fn a_cart_that_fails_to_load_returns_to_the_shelf() {
    let mut a = app_with_carts(&["Broken"]);
    a.apply(Action::Insert);
    a.on_core_failed();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Shelf));
}

#[test]
fn a_cart_that_fails_to_load_says_why_until_a_button_is_pressed() {
    let mut a = app_with_carts(&["Broken"]);
    a.apply(Action::Insert);
    a.on_core_failed();
    a.launch_failed("The core crashed".into());
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Shelf));
    assert_eq!(
        a.launch_error().map(|(_, why)| why.as_str()),
        Some("The core crashed")
    );
    let texts: Vec<String> = a.launch_error_texts().into_iter().map(|(t, _)| t).collect();
    assert!(texts.iter().any(|t| t == "The core crashed"), "{texts:?}");

    a.apply(Action::GbaDown(Btn::A));
    assert!(a.launch_error().is_none(), "the press did not clear it");
    assert!(
        matches!(a.phase(), Phase::Shelf),
        "the press that cleared it also started the game"
    );
}

#[test]
fn a_failure_is_only_said_for_a_cart_on_its_way_out() {
    let mut a = app_with_carts(&["Fine"]);
    a.launch_failed("The core crashed".into());
    assert!(a.launch_error().is_none());
}

#[test]
fn a_refused_cart_pushes_back_out_from_where_it_caught() {
    let mut a = app_with_carts(&["Broken"]);
    a.apply(Action::Insert);
    for _ in 0..6 {
        a.update(1.0 / 60.0);
    }
    let caught = a.seat();
    assert!(
        caught > 0.05 && caught < 0.95,
        "test needs a part seated cart, got {caught}"
    );
    a.on_core_failed();
    assert!(
        (a.seat() - caught).abs() < 1e-3,
        "cart jumped from {caught} to {}",
        a.seat()
    );
}

#[test]
fn an_empty_shelf_has_nothing_to_insert() {
    let mut a = app_with_carts(&[]);
    a.apply(Action::Insert);
    assert!(matches!(a.phase(), Phase::Shelf));
}

#[test]
fn face_buttons_drive_the_shelf_only_while_it_is_showing() {
    let mut a = app_with_carts(&["Emerald", "Wars"]);
    a.apply(Action::GbaDown(Btn::Right));
    play(&mut a);
    let Phase::Inserting { cart, .. } = a.phase() else {
        panic!("A on the shelf did not insert: {:?}", a.phase())
    };
    assert_eq!(cart, "Wars");

    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    a.apply(Action::GbaDown(Btn::Left));
    a.apply(Action::Eject);
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    a.apply(Action::Insert);
    let Phase::Inserting { cart, .. } = a.phase() else {
        panic!("insert after eject did nothing: {:?}", a.phase())
    };
    assert_eq!(cart, "Wars", "the game's d-pad moved the shelf behind it");
}

#[test]
fn a_held_direction_walks_the_shelf_and_a_release_stops_it() {
    let mut a = app_with_carts(&["A", "B", "C", "D", "E", "F", "G"]);
    a.apply(Action::GbaDown(Btn::Right));
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    a.apply(Action::GbaUp(Btn::Right));
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    play(&mut a);
    let Phase::Inserting { cart, .. } = a.phase() else {
        panic!("A on the shelf did not insert: {:?}", a.phase())
    };
    assert_eq!(cart, "C", "one press and one repeat, then nothing");
}

fn app_with_platforms(carts: &[(Platform, &str)]) -> App {
    App::new(
        carts
            .iter()
            .map(|(platform, stem)| Cart {
                platform: *platform,
                stem: (*stem).to_string(),
                rom: format!(
                    "Games/{}/{stem}.{}",
                    platform.dir_name(),
                    platform.extensions()[0]
                )
                .into(),
                label: None,
                code: String::new(),
                shell: None,
                title: stem.to_uppercase(),
            })
            .collect(),
    )
}

fn tap(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

#[test]
fn the_shoulders_ring_over_the_shelves() {
    let mut a = app_with_platforms(&[(Platform::Gba, "Emerald"), (Platform::Gb, "Tetris")]);
    assert_eq!(a.selected_stem(), Some("Emerald"));
    tap(&mut a, Btn::R1);
    assert_eq!(
        a.selected_stem(),
        Some("Tetris"),
        "R1 did not reach the Game Boy shelf"
    );
    tap(&mut a, Btn::R1);
    assert_eq!(
        a.selected_stem(),
        Some("Emerald"),
        "the ring did not come back round"
    );
    tap(&mut a, Btn::L1);
    assert_eq!(
        a.selected_stem(),
        Some("Tetris"),
        "L1 did not reach the Game Boy shelf"
    );
}

#[test]
fn a_colour_cart_stands_on_a_shelf_of_its_own() {
    let mut a = app_with_platforms(&[
        (Platform::Gba, "Emerald"),
        (Platform::Gb, "Tetris"),
        (Platform::Gbc, "Chromatic"),
    ]);
    tap(&mut a, Btn::R1);
    assert_eq!(a.selected_stem(), Some("Tetris"));
    tap(&mut a, Btn::R1);
    assert_eq!(
        a.selected_stem(),
        Some("Chromatic"),
        "the Colour cart shares the Game Boy shelf"
    );
    tap(&mut a, Btn::R1);
    assert_eq!(
        a.selected_stem(),
        Some("Emerald"),
        "three shelves did not ring back round to the first"
    );
    tap(&mut a, Btn::L1);
    assert_eq!(a.selected_stem(), Some("Chromatic"));
}

#[test]
fn every_shelf_keeps_the_cart_it_was_left_on() {
    let mut a = app_with_platforms(&[
        (Platform::Gba, "Emerald"),
        (Platform::Gba, "Fusion"),
        (Platform::Gb, "Tetris"),
        (Platform::Gb, "Zelda"),
    ]);
    tap(&mut a, Btn::Right);
    assert_eq!(a.selected_stem(), Some("Fusion"));
    tap(&mut a, Btn::R1);
    assert_eq!(a.selected_stem(), Some("Tetris"));
    tap(&mut a, Btn::Right);
    assert_eq!(a.selected_stem(), Some("Zelda"));

    tap(&mut a, Btn::L1);
    assert_eq!(
        a.selected_stem(),
        Some("Fusion"),
        "the Game Boy Advance shelf forgot where it was"
    );
    tap(&mut a, Btn::R1);
    assert_eq!(
        a.selected_stem(),
        Some("Zelda"),
        "the Game Boy shelf forgot where it was"
    );
}

#[test]
fn a_shelf_comes_back_settled_where_it_was_left() {
    let mut a = app_with_platforms(&[
        (Platform::Gba, "Aaa"),
        (Platform::Gba, "Bbb"),
        (Platform::Gba, "Ccc"),
        (Platform::Gb, "Tetris"),
    ]);
    let faces: Vec<TexId> = (0..4).map(|i| TexId::from_raw(700 + i)).collect();
    a.set_faces(faces.clone());
    tap(&mut a, Btn::Right);
    tap(&mut a, Btn::Right);
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    let settled = tex_at(&frame(&a), faces[2])
        .expect("no face for the selected cart")
        .1;

    tap(&mut a, Btn::R1);
    assert!(
        tex_at(&frame(&a), faces[3]).is_some(),
        "the Game Boy cart has no face of its own"
    );
    tap(&mut a, Btn::L1);
    a.update(1.0 / 60.0);
    let back = tex_at(&frame(&a), faces[2])
        .expect("no face on the way back")
        .1;
    assert!(
        (back[0] - settled[0]).abs() < 1.0,
        "the row came back at {} rather than settled at {}",
        back[0],
        settled[0]
    );
}

#[test]
fn the_shoulders_do_nothing_when_there_is_one_shelf_to_be_on() {
    let mut a = app_with_platforms(&[(Platform::Gba, "Emerald"), (Platform::Gba, "Fusion")]);
    for btn in [Btn::L1, Btn::R1] {
        tap(&mut a, btn);
        assert_eq!(
            a.selected_stem(),
            Some("Emerald"),
            "{btn:?} moved a shelf with no neighbour"
        );
        assert_eq!(
            a.toast(),
            None,
            "{btn:?} said something about doing nothing"
        );
        assert_eq!(
            a.shelf_shake(),
            0.0,
            "{btn:?} refused where it should have done nothing"
        );
    }
}

#[test]
fn the_switch_changes_the_name_on_the_band_and_says_nothing() {
    let mut a = app_with_platforms(&[
        (Platform::Gba, "Emerald"),
        (Platform::Gb, "Tetris"),
        (Platform::Gbc, "Chromatic"),
    ]);
    assert_eq!(
        a.shelf_platform_name(),
        Some("Game Boy Advance"),
        "the card did not open on the GBA"
    );
    for (btn, want) in [
        (Btn::R1, "Game Boy"),
        (Btn::R1, "Game Boy Color"),
        (Btn::R1, "Game Boy Advance"),
        (Btn::L1, "Game Boy Color"),
    ] {
        a.apply_at(Action::GbaDown(btn), 1_000);
        assert_eq!(
            a.shelf_platform_name(),
            Some(want),
            "{btn:?} left the wrong name on the case"
        );
        assert_eq!(a.toast(), None, "{btn:?} put a banner up over the carts");
    }
    a.update(5.0);
    assert_eq!(
        a.shelf_platform_name(),
        Some("Game Boy Color"),
        "the name faded"
    );
}

#[test]
fn a_card_on_one_shelf_names_nothing_because_there_is_nowhere_to_switch_to() {
    let mut alone = app_with_platforms(&[(Platform::Gba, "Emerald"), (Platform::Gba, "Fusion")]);
    assert_eq!(
        alone.shelf_platform_name(),
        None,
        "a card with only Game Boy Advance carts named its platform anyway"
    );
    for btn in [Btn::L1, Btn::R1] {
        alone.apply_at(Action::GbaDown(btn), 1_000);
        assert_eq!(
            alone.shelf_platform_name(),
            None,
            "{btn:?} named a shelf on a card that has one"
        );
    }

    let two = app_with_platforms(&[(Platform::Gba, "Emerald"), (Platform::Gb, "Tetris")]);
    assert_eq!(
        two.shelf_platform_name(),
        Some("Game Boy Advance"),
        "a card with two shelves did not say which one it was on"
    );
}

#[test]
fn the_carousel_opens_on_a_shelf_that_has_carts() {
    let a = app_with_platforms(&[(Platform::Gbc, "Chromatic")]);
    assert_eq!(a.selected_stem(), Some("Chromatic"));
}

#[test]
fn the_shoulders_belong_to_the_game_while_one_is_playing() {
    let mut a = app_with_platforms(&[
        (Platform::Gba, "Emerald"),
        (Platform::Gba, "Fusion"),
        (Platform::Gb, "Tetris"),
    ]);
    a.apply(Action::Insert);
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    tap(&mut a, Btn::R1);
    assert_eq!(a.toast(), None, "the game's shoulder button named a shelf");
    assert_eq!(
        a.selected_stem(),
        Some("Emerald"),
        "the game's shoulder button switched the shelf behind it"
    );
}

#[test]
fn a_ds_game_gets_its_shoulders_and_select_with_x() {
    let mut a = app_with_platforms(&[(Platform::Nds, "Mario 64 DS")]);
    assert!(!a.game_menu_chord(), "the shelf lost Select + X");
    a.apply(Action::Insert);
    a.on_core_ready();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Playing { .. }));
    a.set_platform(Platform::Nds);
    assert!(a.taken_buttons().is_empty(), "slot kept L and R");
    assert!(a.game_menu_chord(), "DraStic's menu cannot be opened");
}

#[test]
fn a_held_direction_does_not_follow_the_shelf_it_was_pressed_on() {
    let mut a = app_with_platforms(&[
        (Platform::Gba, "Aaa"),
        (Platform::Gba, "Bbb"),
        (Platform::Gba, "Ccc"),
        (Platform::Gb, "Tetris"),
    ]);
    a.apply_at(Action::GbaDown(Btn::Right), 0);
    assert_eq!(a.selected_stem(), Some("Bbb"));
    a.apply_at(Action::GbaDown(Btn::R1), 10);
    a.apply_at(Action::GbaDown(Btn::L1), 20);
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert_eq!(
        a.selected_stem(),
        Some("Bbb"),
        "the row walked on by itself once the shelf came back"
    );
}

#[test]
fn a_cart_in_flight_is_not_also_left_standing_on_the_shelf() {
    let mut a = app_with_carts(&["Emerald"]);
    a.apply(Action::Insert);
    a.update(0.2);
    let mut out = Vec::new();
    a.draw(&mut out);
    let carts = out
        .iter()
        .filter(|d| match **d {
            Draw::Rect { w, h, .. }
            | Draw::Tex { w, h, .. }
            | Draw::Part { w, h, .. }
            | Draw::Turned { w, h, .. } => {
                w > 200.0
                    && w <= CART_W as f32 + 0.01
                    && (w / h - CART_W as f32 / CART_H as f32).abs() < 0.05
            }
            Draw::Game | Draw::Shot { .. } => false,
        })
        .count();
    assert_eq!(
        carts, 1,
        "the shelf still holds the cart the slot is taking"
    );
}

#[test]
fn the_shelf_shows_the_empty_slot() {
    let a = app_with_carts(&["Emerald", "Zzz"]);
    let mut out = Vec::new();
    a.draw(&mut out);
    assert!(
        out.iter().any(is_mouth),
        "the shelf has no slot, so the cart has nowhere visible to go"
    );
}

#[test]
fn inserting_still_has_a_mouth_to_go_into() {
    let mut a = app_with_carts(&["Emerald"]);
    a.apply(Action::Insert);
    a.update(1.0 / 60.0);
    let mut out = Vec::new();
    a.draw(&mut out);
    assert!(
        out.iter().any(is_mouth),
        "the cart has nothing to slide into"
    );
}

#[test]
fn eject_returns_to_the_shelf_only_once_the_cart_is_out() {
    let mut a = playing("Emerald");
    a.apply(Action::Eject);
    dark(&mut a);
    while a.seat() > 0.0 {
        assert!(
            matches!(a.phase(), Phase::Ejecting { .. }),
            "the shelf came back with the cart {} of the way in",
            a.seat()
        );
        a.update(1.0 / 60.0);
    }
    a.update(1.0 / 60.0);
    assert!(matches!(a.phase(), Phase::Shelf));
}

fn dark(a: &mut App) {
    for _ in 0..300 {
        if a.screen_power() == 0.0 {
            return;
        }
        a.update(1.0 / 60.0);
    }
    panic!("the screen never went dark");
}

fn lists_game(a: &App) -> bool {
    let mut out = Vec::new();
    a.draw(&mut out);
    out.iter().any(|d| matches!(d, Draw::Game))
}

#[test]
fn the_game_layer_is_listed_only_once_the_screen_is_up() {
    let mut a = app_with_carts(&["Emerald", "Zzz"]);
    a.set_game_ready(true);
    a.apply(Action::Insert);
    a.on_core_ready();
    while a.seat() < 1.0 {
        a.update(1.0 / 60.0);
        assert!(
            !lists_game(&a),
            "the picture is drawn while the cart is still going in"
        );
    }
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    assert!(lists_game(&a), "the game never reached the draw list");
}

#[test]
fn the_cart_waits_for_the_screen_to_go_dark() {
    let d = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    let mut a = common::app_playing_in(d.path(), "Emerald");
    a.apply(Action::Eject);
    while a.screen_power() > 0.0 {
        assert_eq!(
            a.seat(),
            1.0,
            "the cart started leaving while the screen was still lit"
        );
        a.update(1.0 / 60.0);
        assert!(a.now() < 5_000, "the screen never went dark");
    }
    for _ in 0..40 {
        a.update(1.0 / 60.0);
    }
    assert!(
        a.seat() < 1.0,
        "the cart never left once the screen was dark"
    );
}

#[test]
fn eject_is_the_insert_backwards() {
    let d = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    let mut a = common::app_playing_in(d.path(), "Emerald");
    a.apply(Action::Eject);
    let first = a.screen_power();
    a.update(1.0 / 60.0);
    assert!(a.screen_power() < first, "the screen is not closing");
}

#[test]
fn the_quick_menu_opens_from_the_shelf_and_nowhere_else() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    let (mut s, _motor) = common::session_with_platform(d.path());

    assert!(
        matches!(s.app().phase(), slot::app::Phase::Shelf),
        "not on the shelf: {:?}",
        s.app().phase()
    );
    s.app_mut().apply(slot_input::Action::QuickMenu);
    assert!(matches!(
        s.app().phase(),
        slot::app::Phase::QuickMenu { .. }
    ));

    s.app_mut()
        .apply(slot_input::Action::GbaDown(slot_input::Btn::B));
    s.app_mut().apply(slot_input::Action::Insert);
    s.app_mut().apply(slot_input::Action::QuickMenu);
    assert!(
        !matches!(s.app().phase(), slot::app::Phase::QuickMenu { .. }),
        "a menu opened over a seated cart"
    );
}

#[test]
fn both_b_and_menu_take_the_about_screen_back_to_the_quick_menu() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    for out in [
        slot_input::Action::GbaDown(slot_input::Btn::B),
        slot_input::Action::QuickMenu,
    ] {
        let (mut s, _motor) = common::session_with_platform(d.path());
        s.app_mut().apply(slot_input::Action::QuickMenu);
        for _ in 0..slot_ui::QuickRow::About.position(&[]) {
            s.app_mut()
                .apply(slot_input::Action::GbaDown(slot_input::Btn::Down));
        }
        s.app_mut()
            .apply(slot_input::Action::GbaDown(slot_input::Btn::A));
        assert!(matches!(s.app().phase(), slot::app::Phase::About));
        s.app_mut().apply(out);
        assert_eq!(
            s.app().quick_menu(),
            Some(slot_ui::QuickRow::About),
            "{out:?} did not take the label back to the menu"
        );
    }
}

fn on_shelf(stems: &[&str]) -> (tempfile::TempDir, App) {
    booted_on_shelf(common::tmp_root_with_carts(stems))
}

fn on_shelf_gb(stems: &[&str]) -> (tempfile::TempDir, App) {
    booted_on_shelf(common::tmp_root_with_gb_carts(stems))
}

fn booted_on_shelf(d: tempfile::TempDir) -> (tempfile::TempDir, App) {
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..Default::default()
        },
    )
    .unwrap();
    let app = App::boot(d.path());
    (d, app)
}

#[test]
fn start_opens_the_core_list_and_nothing_on_a_system_with_one_core() {
    let (_d, mut ws) = booted_on_shelf(common::tmp_root_with_ws_carts(&["Gunpey", "Zzz"]));
    ws.apply(Action::GbaDown(Btn::Start));
    assert!(
        matches!(ws.phase(), Phase::Shelf),
        "START on a one-core WonderSwan cart left the shelf: {:?}",
        ws.phase()
    );
    assert_eq!(ws.shelf_shake(), 0.0, "START on a WonderSwan cart shook");

    let (_d, mut gb) = on_shelf_gb(&["Tetris", "Zzz"]);
    gb.apply(Action::GbaDown(Btn::Start));
    assert!(
        matches!(gb.phase(), Phase::Cores { .. }),
        "a Game Boy cart's cores are a list: {:?}",
        gb.phase()
    );

    // The GBA lists every core it has, armGBA among them, the same as every other system.
    let (_d, mut gba) = on_shelf(&["Emerald", "Zzz"]);
    gba.apply(Action::GbaDown(Btn::Start));
    assert!(
        matches!(gba.phase(), Phase::Cores { .. }),
        "a GBA cart's cores are a list: {:?}",
        gba.phase()
    );
    let Some(PageModel::List(page)) = gba.page_model() else {
        panic!("the GBA core list is not a list page");
    };
    let names: Vec<&str> = page.rows.iter().map(|r| r.label.as_str()).collect();
    assert!(names.contains(&"armGBA"), "armGBA is missing: {names:?}");
}

fn frame(app: &App) -> Vec<Draw> {
    let mut out = Vec::new();
    app.draw(&mut out);
    out
}

fn tex_at(out: &[Draw], want: TexId) -> Option<(usize, [f32; 4])> {
    out.iter().enumerate().find_map(|(i, d)| match *d {
        Draw::Tex {
            x, y, w, h, tex, ..
        } if tex == want => Some((i, [x, y, w, h])),
        _ => None,
    })
}

fn turned_at(out: &[Draw], want: TexId) -> Option<(usize, [f32; 4], f32)> {
    out.iter().enumerate().find_map(|(i, d)| match *d {
        Draw::Turned {
            x,
            y,
            w,
            h,
            tex,
            turn,
            ..
        } if tex == want => Some((i, [x, y, w, h], turn)),
        _ => None,
    })
}

fn session_playing(root: &Path) -> Session {
    common::clocked(root);
    let mut s = Session::boot(root.to_path_buf());
    s.feed([RawEvent::Down(Btn::A)], 16);
    s.feed([RawEvent::Up(Btn::A)], 32);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !matches!(s.app().phase(), Phase::Playing { .. }) {
        assert!(Instant::now() < deadline, "the cart never seated");
        s.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
    }
    s
}

const GB_WINDOW: [f32; 4] = [40.0 / 240.0, 0.0, 160.0 / 240.0, 1.0];
/// Actual size on a 3:2 panel: SP Screen's band draws the GB picture exactly as Integer does, so
/// it is offered, and drawn, as Integer's crop of the 160x144 picture.
const GB_ACTUAL: [f32; 4] = [40.0 / 240.0, 8.0 / 160.0, 160.0 / 240.0, 144.0 / 160.0];

fn pad(s: &Session) -> u16 {
    s.emu().expect("no core in the slot").input().0
}

#[test]
fn l_and_r_change_the_mode_on_a_game_boy_cart_and_not_on_a_gba_one() {
    let d = common::tmp_root_with_gb_carts(&["Tetris", "Zzz"]);
    let mut s = session_playing(d.path());
    assert_eq!(
        s.app().source_rect(),
        GB_ACTUAL,
        "it did not open actual size"
    );

    s.feed([RawEvent::Down(Btn::L1)], 100);
    assert_eq!(
        s.app().source_rect(),
        GB_WINDOW,
        "L did not stretch the picture"
    );
    assert_eq!(pad(&s) & ButtonMask::L, 0, "L reached the game as well");
    s.feed([RawEvent::Up(Btn::L1)], 120);

    s.feed([RawEvent::Down(Btn::R1)], 200);
    assert_eq!(s.app().source_rect(), GB_ACTUAL, "R did not give it back");
    assert_eq!(pad(&s) & ButtonMask::R, 0, "R reached the game as well");
    s.feed([RawEvent::Up(Btn::R1)], 220);

    let d = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    let mut s = session_playing(d.path());
    s.feed([RawEvent::Down(Btn::L1)], 100);
    assert_ne!(pad(&s) & ButtonMask::L, 0, "the GBA lost its own L");
    s.feed([RawEvent::Down(Btn::R1)], 120);
    assert_ne!(pad(&s) & ButtonMask::R, 0, "the GBA lost its own R");
    assert_eq!(
        s.app().source_rect(),
        WHOLE_TEXTURE,
        "a GBA picture moved when its shoulders were pressed"
    );
}

#[test]
fn a_shoulder_held_across_the_insert_does_not_stick_on_the_pad() {
    let d = common::tmp_root_with_gb_carts(&["Tetris", "Zzz"]);
    common::clocked(d.path());
    let mut s = Session::boot(d.path().to_path_buf());
    // L1 goes down once the cart is going in: on the shelf it would turn to the apps.
    s.feed([RawEvent::Down(Btn::A)], 16);
    s.feed([RawEvent::Up(Btn::A)], 32);
    s.feed([RawEvent::Down(Btn::L1)], 48);
    let deadline = Instant::now() + Duration::from_secs(10);
    while !matches!(s.app().phase(), Phase::Playing { .. }) {
        assert!(Instant::now() < deadline, "the cart never seated");
        s.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
    }
    s.feed([RawEvent::Up(Btn::L1)], 1000);
    assert_eq!(
        pad(&s) & ButtonMask::L,
        0,
        "the pad is still holding L after the finger came off it"
    );
}

#[test]
fn a_shoulder_still_held_when_the_cart_seats_never_reaches_a_game_boy_core() {
    for (label, root, want_held) in [
        (
            "Game Boy",
            common::tmp_root_with_gb_carts(&["Tetris", "Zzz"]),
            false,
        ),
        (
            "Game Boy Advance",
            common::tmp_root_with_carts(&["Emerald", "Zzz"]),
            true,
        ),
    ] {
        common::clocked(root.path());
        let mut s = Session::boot(root.path().to_path_buf());
        // L1 goes down once the cart is going in: on the shelf it would turn to the apps.
        s.feed([RawEvent::Down(Btn::A)], 16);
        s.feed([RawEvent::Up(Btn::A)], 32);
        s.feed([RawEvent::Down(Btn::L1)], 48);
        let deadline = Instant::now() + Duration::from_secs(10);
        let mut now = 48;
        while !matches!(s.app().phase(), Phase::Playing { .. }) {
            assert!(Instant::now() < deadline, "{label}: the cart never seated");
            now += 16;
            s.feed([], now);
            s.update(1.0 / 60.0);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(
            pad(&s) & ButtonMask::L != 0,
            want_held,
            "{label}: the core is holding L {} the cart seated under a thumb that never moved",
            if want_held {
                "nowhere after"
            } else {
                "ever since"
            }
        );
    }
}

#[test]
fn the_picture_mode_is_remembered_per_cart() {
    let d = common::tmp_root_with_gb_carts(&["Tetris", "Zzz"]);
    let mut s = session_playing(d.path());
    s.feed([RawEvent::Down(Btn::L1)], 100);
    s.feed([RawEvent::Up(Btn::L1)], 120);
    assert_eq!(video_mode_for(d.path(), "Tetris"), VideoMode::Stretch);
    assert_eq!(
        video_mode_for(d.path(), "Zzz"),
        VideoMode::Actual,
        "the press was recorded against another cart as well"
    );
    drop(s);

    let mut s = session_playing(d.path());
    assert_eq!(
        s.app().source_rect(),
        GB_WINDOW,
        "the cart did not come back stretched"
    );
    s.feed([RawEvent::Down(Btn::R1)], 100);
    assert_eq!(video_mode_for(d.path(), "Tetris"), VideoMode::Actual);
    assert_eq!(s.app().source_rect(), GB_ACTUAL);
}

#[test]
fn a_cart_with_no_line_reads_as_actual_size() {
    let d = common::tmp_root_with_gb_carts(&["Tetris", "Zzz"]);
    assert!(
        !d.path().join(VIDEO_MODE_FILE).exists(),
        "the fixture already wrote the file"
    );
    assert_eq!(video_mode_for(d.path(), "Tetris"), VideoMode::Actual);

    let s = session_playing(d.path());
    assert_eq!(
        s.app().source_rect(),
        GB_ACTUAL,
        "a cart with no line did not open at actual size"
    );
}

#[test]
fn a_chorded_select_never_reaches_the_pad() {
    let d = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    let mut s = session_playing(d.path());
    let (power, backlight) = common::panel(d.path(), Duration::from_secs(180));
    s.app_mut().set_power(power);
    let lit = backlight.load(Ordering::Relaxed);
    assert!(lit > 0 && lit < 9, "the level has to have room to move");

    s.feed([RawEvent::Down(Btn::Select)], 1000);
    assert_eq!(
        pad(&s) & ButtonMask::SELECT,
        0,
        "the game got a SELECT that may yet be a chord"
    );

    s.feed([RawEvent::Down(Btn::Up)], 1120);
    assert_eq!(
        backlight.load(Ordering::Relaxed),
        lit + 1,
        "SELECT+Up stopped being the brightness chord"
    );
    assert_eq!(
        pad(&s) & ButtonMask::UP,
        0,
        "the chord's second key reached the game as well as firing the chord"
    );
    s.feed([RawEvent::Up(Btn::Up)], 1200);
    assert_eq!(
        pad(&s) & ButtonMask::UP,
        0,
        "the release of a swallowed press reached the game on its own"
    );

    s.feed([RawEvent::Up(Btn::Select)], 1400);
    assert_eq!(
        pad(&s) & ButtonMask::SELECT,
        0,
        "the chord's SELECT reached the game on its release"
    );
}

#[test]
fn a_latched_fast_forward_does_not_outlive_the_cart() {
    let d = common::tmp_root_with_carts(&["Emerald", "Zzz"]);
    let mut s = session_playing(d.path());
    s.feed([RawEvent::Down(Btn::R2)], 1000);
    s.feed([RawEvent::Up(Btn::R2)], 1050);
    s.feed([RawEvent::Down(Btn::R2)], 1150);
    s.feed([RawEvent::Up(Btn::R2)], 1200);
    let mut now = run(&mut s, 1200, 2);
    assert_eq!(
        s.app().ff_badge(),
        Some(Icon::FastForwardLatched),
        "the latch never took"
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while s.emu().map(EmuHandle::observed_speed) != Some(Speed::Fast) {
        assert!(Instant::now() < deadline, "the worker never ran fast");
        now = run(&mut s, now, 1);
    }
    s.feed([RawEvent::Down(Btn::Menu)], now + 16);
    now = run(&mut s, now + 1100, 250);
    s.feed([RawEvent::Up(Btn::Menu)], now + 16);
    now += 32;
    assert!(
        matches!(s.app().phase(), Phase::Shelf),
        "the cart never came out"
    );
    s.feed([RawEvent::Down(Btn::A)], now);
    s.feed([RawEvent::Up(Btn::A)], now + 16);
    now += 32;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !matches!(s.app().phase(), Phase::Playing { .. }) {
        assert!(Instant::now() < deadline, "the cart never seated");
        now += 16;
        s.feed([], now);
        s.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
    }
    run(&mut s, now, 60);
    assert_eq!(
        s.app().ff_badge(),
        None,
        "the next cart came up with the last cart's latch still showing"
    );
    assert_ne!(
        s.emu().map(EmuHandle::observed_speed),
        Some(Speed::Fast),
        "the next cart came up fast forwarding off a latch the last one was left holding"
    );
}

fn run(s: &mut Session, from: u64, frames: u64) -> u64 {
    let mut now = from;
    for _ in 0..frames {
        now += 16;
        s.feed([], now);
        s.update(1.0 / 60.0);
        std::thread::sleep(Duration::from_millis(1));
    }
    now
}

#[test]
fn the_colour_shortcut_reaches_the_core_already_running() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    let (mut s, _motor) = common::session_with_platform(d.path());
    s.app_mut().apply(slot_input::Action::Insert);

    let before = s.app().colour_correction();
    s.app_mut()
        .apply(slot_input::Action::ColourCorrectionToggle);

    assert_eq!(
        s.app().colour_correction(),
        !before,
        "the shortcut did not flip the setting"
    );
    assert_eq!(
        s.app_mut().take_colour_correction(),
        Some(!before),
        "the change was written down but never queued for the core already running, which is \
         the whole of what this shortcut is for"
    );
}

#[test]
fn the_colour_shortcut_flips_only_the_system_that_is_playing() {
    let d = common::tmp_root_with_gb_carts(&["Tetris", "Zelda"]);
    let (mut s, _motor) = common::session_with_platform(d.path());
    s.app_mut().apply(slot_input::Action::Insert);
    s.app_mut()
        .apply(slot_input::Action::ColourCorrectionToggle);
    let saved = slot_store::read_slot_state(d.path());
    assert_eq!(
        (
            saved.screen(Platform::Gba).colour_correction,
            saved.screen(Platform::Gb).colour_correction
        ),
        (false, true),
        "a Game Boy game's shortcut did not land on the Game Boy setting alone"
    );
}

#[test]
fn a_game_boy_color_game_keeps_its_own_colour_and_shader() {
    use slot_store::Shader;
    let d = common::tmp_root_with_gbc_carts(&["Crystal", "Oracle"]);
    let (mut s, _motor) = common::session_with_platform(d.path());
    s.app_mut().apply(slot_input::Action::Insert);
    s.app_mut()
        .apply(slot_input::Action::ColourCorrectionToggle);
    s.app_mut().apply(slot_input::Action::ShaderNext);
    let saved = slot_store::read_slot_state(d.path());
    assert_eq!(
        (
            saved.screen(Platform::Gba).colour_correction,
            saved.screen(Platform::Gb).colour_correction,
            saved.screen(Platform::Gbc).colour_correction
        ),
        (false, false, true),
        "a Game Boy Color game's colour shortcut did not land on GBC alone"
    );
    assert_eq!(
        (
            saved.screen(Platform::Gb).shader,
            saved.screen(Platform::Gbc).shader
        ),
        (Shader::Simpletex, Shader::Off),
        "a Game Boy Color game's shader shortcut did not land on GBC alone"
    );
    assert_eq!(s.app().screen_shader(), Shader::Off);
}

#[test]
fn the_colour_shortcut_names_the_state_it_arrived_at() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    let (mut s, _motor) = common::session_with_platform(d.path());
    s.app_mut().apply(slot_input::Action::Insert);

    for _ in 0..2 {
        let want = match s.app().colour_correction() {
            true => slot_ui::Toast::ColourOff,
            false => slot_ui::Toast::ColourOn,
        };
        s.app_mut()
            .apply(slot_input::Action::ColourCorrectionToggle);
        assert_eq!(
            s.app().toast(),
            Some(want),
            "the banner named the state the toggle left, not the one it reached"
        );
    }
}

#[test]
fn select_and_start_flip_the_dpad_onto_the_stick_and_back_and_save_it() {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    let (mut s, _motor) = common::session_with_platform(d.path());
    s.app_mut().apply(slot_input::Action::Insert);
    for (on, said) in [
        (true, slot_ui::Toast::DpadStickOn),
        (false, slot_ui::Toast::DpadStickOff),
    ] {
        s.app_mut().apply(slot_input::Action::DpadStickToggle);
        assert_eq!(s.app().dpad_stick(), on);
        assert_eq!(s.app().toast(), Some(said));
        assert_eq!(slot_store::read_slot_state(d.path()).dpad_stick, on);
    }
}

fn slot_text_alpha(a: &App, tex: slot_ui::TexId) -> f32 {
    let mut out = Vec::new();
    a.draw(&mut out);
    out.iter()
        .find_map(|d| match *d {
            Draw::Tex { tex: t, alpha, .. } if t == tex => Some(alpha),
            _ => None,
        })
        .unwrap_or(0.0)
}

#[test]
fn a_letter_jump_shows_the_letter_in_the_slot_and_fades_like_the_shelf_name() {
    let mut a = app_with_carts(&["Alpha", "Bravo"]);
    let face = slot_ui::TexId::from_raw(77);
    assert_eq!(
        a.slot_text(),
        None,
        "a one shelf card printed something in the slot"
    );

    a.apply(Action::GbaDown(Btn::Down));
    a.apply(Action::GbaUp(Btn::Down));
    assert_eq!(a.slot_text().as_deref(), Some("B"));
    a.set_shelf_platform_face(face, 20);
    a.update(1.0 / 60.0);
    a.update(0.5);
    assert!(slot_text_alpha(&a, face) > 0.0, "the letter never showed");
    a.update(5.0);
    assert_eq!(slot_text_alpha(&a, face), 0.0, "the letter never faded");

    a.apply(Action::GbaDown(Btn::Left));
    a.apply(Action::GbaUp(Btn::Left));
    a.apply(Action::GbaDown(Btn::Down));
    a.apply(Action::GbaUp(Btn::Down));
    assert_eq!(a.slot_text().as_deref(), Some("B"));
    a.update(1.0 / 60.0);
    a.update(0.5);
    assert!(
        slot_text_alpha(&a, face) > 0.0,
        "jumping to the letter already printed did not show it again"
    );
}

#[test]
fn the_shader_shortcut_steps_the_seated_carts_shader_both_ways_and_names_it() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    let (mut s, _motor) = common::session_with_platform(d.path());
    s.app_mut().apply(slot_input::Action::Insert);
    use slot_store::Shader;
    for (action, want, said) in [
        (
            slot_input::Action::ShaderNext,
            Shader::Dot,
            slot_ui::Toast::ShaderDot,
        ),
        (
            slot_input::Action::ShaderNext,
            Shader::Off,
            slot_ui::Toast::ShaderOff,
        ),
        (
            slot_input::Action::ShaderPrev,
            Shader::Dot,
            slot_ui::Toast::ShaderDot,
        ),
        (
            slot_input::Action::ShaderPrev,
            Shader::Grid,
            slot_ui::Toast::ShaderGrid,
        ),
        (
            slot_input::Action::ShaderPrev,
            Shader::Lcd3x,
            slot_ui::Toast::ShaderLcd3x,
        ),
    ] {
        s.app_mut().apply(action);
        assert_eq!(
            slot_store::read_slot_state(d.path())
                .screen(Platform::Gba)
                .shader,
            want,
            "{action:?}"
        );
        assert_eq!(s.app().toast(), Some(said), "{action:?}");
    }
    assert_eq!(
        slot_store::read_slot_state(d.path())
            .screen(Platform::Gb)
            .shader,
        Shader::Simpletex,
        "a GBA cart moved the Game Boy shader"
    );
}

#[test]
fn the_shader_shortcut_does_nothing_on_the_shelf() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    let (mut s, _motor) = common::session_with_platform(d.path());
    let before = slot_store::read_slot_state(d.path());
    s.app_mut().apply(slot_input::Action::ShaderNext);
    let after = slot_store::read_slot_state(d.path());
    assert_eq!(
        (
            after.screen(Platform::Gba).shader,
            after.screen(Platform::Gb).shader
        ),
        (
            before.screen(Platform::Gba).shader,
            before.screen(Platform::Gb).shader
        )
    );
    assert_eq!(s.app().toast(), None);
}

#[test]
fn the_shader_shortcut_does_nothing_in_the_save_state_switcher() {
    let d = common::tmp_root_with_carts(&["Emerald", "Fusion"]);
    slot_store::StateRing::new(d.path(), Platform::Gba, Core::Mgba, "Emerald")
        .push(&[1u8; 64], b"png", "2026-08-09_00-00-00")
        .unwrap();
    let mut a = common::app_in_switcher(d.path(), "Emerald");
    assert!(matches!(a.phase(), Phase::Polaroids { .. }));
    let before = slot_store::read_slot_state(d.path())
        .screen(Platform::Gba)
        .shader;
    a.apply(Action::ShaderNext);
    a.apply(Action::ShaderPrev);
    a.apply(Action::ShaderPrev);
    assert_eq!(
        slot_store::read_slot_state(d.path())
            .screen(Platform::Gba)
            .shader,
        before
    );
    assert_eq!(a.toast(), None);
}

#[test]
fn a_knulli_auto_state_is_taken_in_before_the_cart_left_in_resumes() {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Saves/GBA")).unwrap();
    std::fs::write(d.path().join("Saves/GBA/Zelda.state.auto"), b"auto").unwrap();

    let _app = App::boot(d.path());

    let core = slot_store::core_for_platform(d.path(), "Zelda", Platform::Gba);
    let ring = slot_store::StateRing::new(d.path(), Platform::Gba, core, "Zelda");
    assert_eq!(ring.read_resume().unwrap().unwrap(), b"auto");
}
