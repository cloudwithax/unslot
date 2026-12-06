mod common;

use std::path::Path;

use common::{tmp_root_with_carts, write_gb_cart};
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, Platform, Recent, SlotState};
use slot_ui::{QuickRow, QuickValue};
use tempfile::TempDir;

fn card() -> TempDir {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_gb_cart(&d, "Tetris", "TETRIS");
    d
}

fn hide_list(root: &Path, text: &str) {
    std::fs::create_dir_all(root.join("Config")).unwrap();
    std::fs::write(root.join("Config/hidden.txt"), text).unwrap();
}

fn boot_with(root: &Path, state: SlotState) -> App {
    write_slot_state(
        root,
        &SlotState {
            clock_set: true,
            ..state
        },
    )
    .expect("write slot.state");
    App::boot(root)
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn settle(a: &mut App) {
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
}

fn go_to(a: &mut App, shelf: &str) -> bool {
    for _ in 0..8 {
        if a.shelf_platform_name() == Some(shelf) {
            return true;
        }
        press(a, Btn::R1);
        settle(a);
    }
    false
}

fn stems(a: &App) -> Vec<String> {
    a.carts()
        .filter(|c| c.platform != Platform::Apps)
        .map(|c| c.stem.clone())
        .collect()
}

#[test]
fn listed_games_leave_the_shelves_and_the_notes_and_odd_names_do_not_matter() {
    let d = card();
    hide_list(
        d.path(),
        "# Disc 2 of a set\n\n  Games/GBA/Fusion.gba \nGames/GBA/Not There.gba\n",
    );
    let a = boot_with(d.path(), SlotState::default());
    assert_eq!(stems(&a), ["Emerald", "Tetris"]);
}

#[test]
fn hidden_games_leave_recents_and_favorites_too() {
    let d = card();
    hide_list(d.path(), "Games/GBA/Fusion.gba\n");
    let mut a = boot_with(
        d.path(),
        SlotState {
            show_recents: true,
            recents: vec![Recent {
                platform: Platform::Gba,
                stem: "Fusion".into(),
            }],
            favorites: vec![
                Recent {
                    platform: Platform::Gba,
                    stem: "Fusion".into(),
                },
                Recent {
                    platform: Platform::Gb,
                    stem: "Tetris".into(),
                },
            ],
            ..SlotState::default()
        },
    );
    assert!(!go_to(&mut a, "Recents"), "an empty Recents showed");
    assert!(go_to(&mut a, "Favorites"));
    assert_eq!(a.selected_stem(), Some("Tetris"));
    press(&mut a, Btn::Right);
    settle(&mut a);
    assert_eq!(
        a.selected_stem(),
        Some("Tetris"),
        "a hidden favorite showed"
    );
}

#[test]
fn a_system_with_every_game_hidden_is_an_empty_shelf() {
    let d = card();
    hide_list(d.path(), "Games/GB/Tetris.gb\n");
    let mut a = boot_with(d.path(), SlotState::default());
    assert!(!go_to(&mut a, "Game Boy"));
}

#[test]
fn holding_b_hides_the_game_and_holding_it_with_hidden_games_shown_brings_it_back() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    let stem = a.selected_stem().unwrap().to_string();

    a.apply_at(Action::GbaDown(Btn::B), 0);
    a.tick_ms(300);
    a.apply_at(Action::GbaUp(Btn::B), 300);
    a.tick_ms(2_000);
    assert!(stems(&a).contains(&stem), "a tap hid it");
    // A tap opens Game Info; close it before holding B on the shelf.
    a.apply_at(Action::GbaDown(Btn::B), 2_100);
    a.apply_at(Action::GbaUp(Btn::B), 2_200);

    a.apply_at(Action::GbaDown(Btn::B), 3_000);
    a.tick_ms(3_899);
    assert!(stems(&a).contains(&stem), "it hid early");
    a.tick_ms(3_900);
    assert!(!stems(&a).contains(&stem));
    let list = std::fs::read_to_string(d.path().join("Config/hidden.txt")).unwrap();
    assert_eq!(list, format!("Games/GBA/{stem}.gba\n"));
    a.apply_at(Action::GbaUp(Btn::B), 4_000);

    let mut a = boot_with(
        d.path(),
        SlotState {
            show_hidden: true,
            ..SlotState::default()
        },
    );
    assert!(stems(&a).contains(&stem));
    let at = a.carts().position(|c| c.stem == stem).unwrap();
    assert!(a.carts().count() > at);
    while a.selected_stem() != Some(stem.as_str()) {
        press(&mut a, Btn::Right);
        settle(&mut a);
    }
    a.apply_at(Action::GbaDown(Btn::B), 10_000);
    a.tick_ms(10_900);
    a.apply_at(Action::GbaUp(Btn::B), 11_000);
    let list = std::fs::read_to_string(d.path().join("Config/hidden.txt")).unwrap();
    assert_eq!(list, "");
    let a = boot_with(d.path(), SlotState::default());
    assert!(
        stems(&a).contains(&stem),
        "it stayed hidden after a restart"
    );
}

#[test]
fn show_hidden_games_is_flipped_from_the_general_page_and_saved() {
    let d = card();
    hide_list(d.path(), "Games/GBA/Fusion.gba\n");
    let mut a = boot_with(d.path(), SlotState::default());
    settle(&mut a);
    assert_eq!(stems(&a), ["Emerald", "Tetris"]);
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::General.position(&[]) {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    for _ in 0..QuickRow::ShowHidden.position(&a.hidden_rows()) {
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::ShowHidden));
    assert_eq!(a.quick_value(QuickRow::ShowHidden), Some(QuickValue::Hide));
    press(&mut a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::ShowHidden), Some(QuickValue::Show));
    assert!(read_slot_state(d.path()).show_hidden);
    assert_eq!(stems(&a), ["Emerald", "Fusion", "Tetris"]);
    press(&mut a, Btn::Right);
    assert_eq!(stems(&a), ["Emerald", "Tetris"]);
}

#[test]
fn done_on_an_empty_search_takes_the_slot_to_a_game_that_is_not_hidden() {
    let d = card();
    hide_list(d.path(), "Games/GBA/Fusion.gba\n");
    let mut a = boot_with(d.path(), SlotState::default());
    for _ in 0..10 {
        press(&mut a, Btn::X);
        assert!(
            matches!(a.phase(), Phase::Keyboard { .. }),
            "{:?}",
            a.phase()
        );
        press(&mut a, Btn::Start);
        assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
        assert_ne!(a.selected_stem(), Some("Fusion"));
    }
}

#[test]
fn random_games_do_not_repeat_back_to_back() {
    let d = card();
    let mut a = boot_with(d.path(), SlotState::default());
    let mut last = None;
    for _ in 0..30 {
        press(&mut a, Btn::X);
        press(&mut a, Btn::Start);
        settle(&mut a);
        let now = a.selected_stem().unwrap().to_string();
        assert_ne!(Some(&now), last.as_ref());
        last = Some(now);
    }
}
