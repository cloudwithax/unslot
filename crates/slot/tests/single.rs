mod common;

use common::{app_playing_in, boot, tmp_root_with_carts};
use slot::app::Phase;
use slot_input::Action;
use slot_store::{write_slot_state, SlotState};
use slot_ui::QuickRow;

#[test]
fn one_cart_boots_straight_into_the_game() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let a = boot(d.path());
    assert!(a.single_cart());
    assert!(
        matches!(a.phase(), Phase::Inserting { .. }),
        "the shelf should be unreachable"
    );
}

#[test]
fn one_cart_boots_even_when_slot_state_names_a_cart_that_is_gone() {
    let d = tmp_root_with_carts(&["Emerald"]);
    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Deleted".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let a = boot(d.path());
    assert!(matches!(a.phase(), Phase::Inserting { .. }));
}

#[test]
fn the_only_cart_still_ejects_to_the_shelf() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    assert!(!a.in_game_hidden().contains(&QuickRow::ExitGame));
    a.apply(Action::Eject);
    for _ in 0..240 {
        a.update(1.0 / 60.0);
    }
    assert!(
        matches!(a.phase(), Phase::Shelf),
        "there was no way out of the only game on the card"
    );
}

#[test]
fn two_carts_still_show_the_shelf_and_still_eject() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let a = boot(d.path());
    assert!(!a.single_cart());
    assert!(matches!(a.phase(), Phase::Shelf));
    let mut a2 = app_playing_in(d.path(), "Emerald");
    a2.apply(Action::Eject);
    assert!(matches!(a2.phase(), Phase::Ejecting { .. }));
}

#[test]
fn a_single_cart_that_will_not_load_falls_back_to_the_shelf() {
    let d = tmp_root_with_carts(&["Broken"]);
    let mut a = boot(d.path());
    a.on_core_failed();
    for _ in 0..120 {
        a.update(1.0 / 60.0);
    }
    assert!(matches!(a.phase(), Phase::Shelf));
}

#[test]
fn one_ds_game_boots_straight_into_the_game_as_any_cart_does() {
    let d = tmp_root_with_carts(&[]);
    std::fs::create_dir_all(d.path().join("Games/NDS")).unwrap();
    std::fs::write(d.path().join("Games/NDS/Mario 64 DS.nds"), "nds").unwrap();
    let a = boot(d.path());
    assert!(a.single_cart());
    assert!(matches!(a.phase(), Phase::Inserting { .. }));
    assert!(
        !d.path().join(".unslot-port").exists(),
        "slot quit for DraStic"
    );
}
