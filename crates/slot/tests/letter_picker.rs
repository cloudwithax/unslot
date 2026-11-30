mod common;

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, SlotState};
use slot_ui::{LETTERS_CLOSE_MS, LETTERS_HOLD_MS, LETTERS_IDLE_MS};
use tempfile::TempDir;

const T: u64 = 10_000;
/// Filed as Advance Wars, Banjo, Bomberman, Castlevania, Contra, Zelda.
const SHELF: &[&str] = &[
    "Zelda",
    "Contra",
    "Bomberman",
    "Advance Wars",
    "Castlevania",
    "Banjo",
];

fn on_shelf(stems: &[&str]) -> (TempDir, App) {
    let d = tmp_root_with_carts(stems);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .expect("write slot.state");
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
    a.tick_ms(T - 1_000);
    (d, a)
}

fn open(a: &App) -> bool {
    a.letter_picker().is_some_and(|p| !p.closing())
}

/// Holds Right from the first cart, which steps once to Banjo, until the letters open.
fn opened() -> (TempDir, App) {
    let (d, mut a) = on_shelf(SHELF);
    assert_eq!(a.selected_stem(), Some("Advance Wars"));
    a.apply_at(Action::GbaDown(Btn::Right), T);
    a.tick_ms(T + LETTERS_HOLD_MS);
    assert!(open(&a), "the letters did not open");
    (d, a)
}

#[test]
fn holding_right_three_seconds_opens_the_letters_and_not_a_moment_before() {
    let (_d, mut a) = on_shelf(SHELF);
    a.apply_at(Action::GbaDown(Btn::Right), T);
    a.tick_ms(T + 2_900);
    assert!(a.letter_picker().is_none(), "open at 2.9 s");
    a.tick_ms(T + LETTERS_HOLD_MS - 1);
    assert!(a.letter_picker().is_none(), "open before 3 s");
    a.tick_ms(T + LETTERS_HOLD_MS);
    let picker = a.letter_picker().expect("open at 3 s");
    assert_eq!(picker.letters(), &['A', 'B', 'C', 'Z']);
    assert_eq!(picker.lit(), 'B', "the selected cart's letter starts lit");
}

#[test]
fn holding_left_opens_them_too() {
    let (_d, mut a) = on_shelf(SHELF);
    a.apply_at(Action::GbaDown(Btn::Left), T);
    a.tick_ms(T + LETTERS_HOLD_MS);
    assert!(open(&a));
}

#[test]
fn letting_go_before_three_seconds_keeps_the_shelf() {
    let (_d, mut a) = on_shelf(SHELF);
    a.apply_at(Action::GbaDown(Btn::Right), T);
    a.apply_at(Action::GbaUp(Btn::Right), T + 2_500);
    a.tick_ms(T + 6_000);
    assert!(a.letter_picker().is_none());
    assert_eq!(a.selected_stem(), Some("Banjo"));
}

#[test]
fn a_jumps_to_the_first_cart_of_the_lit_letter() {
    let (_d, mut a) = opened();
    let at = T + LETTERS_HOLD_MS;
    // The press that opened them lets go without stepping anything.
    a.apply_at(Action::GbaUp(Btn::Right), at + 100);
    assert_eq!(a.letter_picker().map(|p| p.lit()), Some('B'));
    a.apply_at(Action::GbaDown(Btn::Right), at + 200);
    a.apply_at(Action::GbaUp(Btn::Right), at + 250);
    assert_eq!(a.letter_picker().map(|p| p.lit()), Some('C'));
    a.apply_at(Action::GbaDown(Btn::A), at + 300);
    assert_eq!(a.selected_stem(), Some("Castlevania"));
    assert!(!open(&a), "A left the letters open");
    a.apply_at(Action::GbaUp(Btn::A), at + 350);
    assert!(
        matches!(a.phase(), Phase::Shelf),
        "A's release played the cart"
    );
    a.tick_ms(at + 300 + LETTERS_CLOSE_MS);
    assert!(a.letter_picker().is_none());
}

#[test]
fn left_wraps_round_to_the_last_letter() {
    let (_d, mut a) = opened();
    let at = T + LETTERS_HOLD_MS;
    a.apply_at(Action::GbaDown(Btn::Left), at + 100);
    a.apply_at(Action::GbaDown(Btn::Left), at + 200);
    assert_eq!(a.letter_picker().map(|p| p.lit()), Some('Z'));
    a.apply_at(Action::GbaDown(Btn::A), at + 300);
    assert_eq!(a.selected_stem(), Some("Zelda"));
}

#[test]
fn b_closes_them_where_the_shelf_was() {
    let (_d, mut a) = opened();
    let at = T + LETTERS_HOLD_MS;
    a.apply_at(Action::GbaDown(Btn::Right), at + 100);
    a.apply_at(Action::GbaDown(Btn::B), at + 200);
    assert!(!open(&a));
    assert_eq!(a.selected_stem(), Some("Banjo"));
    a.tick_ms(at + 200 + LETTERS_CLOSE_MS);
    assert!(a.letter_picker().is_none());
}

#[test]
fn the_menu_button_closes_them_without_opening_the_menu() {
    let (_d, mut a) = opened();
    a.apply_at(Action::QuickMenu, T + LETTERS_HOLD_MS + 100);
    assert!(!open(&a));
    assert!(matches!(a.phase(), Phase::Shelf));
    assert_eq!(a.selected_stem(), Some("Banjo"));
}

#[test]
fn nothing_else_reaches_the_shelf_under_them() {
    let (_d, mut a) = opened();
    let at = T + LETTERS_HOLD_MS;
    for (i, b) in [Btn::X, Btn::Y, Btn::Start, Btn::Select, Btn::L1, Btn::R1]
        .into_iter()
        .enumerate()
    {
        a.apply_at(Action::GbaDown(b), at + 100 + i as u64 * 10);
        a.apply_at(Action::GbaUp(b), at + 105 + i as u64 * 10);
        assert!(matches!(a.phase(), Phase::Shelf), "{b:?}: {:?}", a.phase());
        assert!(open(&a), "{b:?} closed the letters");
        assert_eq!(a.core_picker(), None, "{b:?} opened the core picker");
    }
    assert_eq!(a.selected_stem(), Some("Banjo"));
}

#[test]
fn ten_seconds_untouched_puts_them_away() {
    let (_d, mut a) = opened();
    let at = T + LETTERS_HOLD_MS;
    a.tick_ms(at + LETTERS_IDLE_MS - 1);
    assert!(open(&a), "closed before ten seconds");
    a.tick_ms(at + LETTERS_IDLE_MS);
    assert!(!open(&a), "still open after ten seconds");
    assert_eq!(a.selected_stem(), Some("Banjo"));
    a.tick_ms(at + LETTERS_IDLE_MS + LETTERS_CLOSE_MS);
    assert!(a.letter_picker().is_none());
}

#[test]
fn a_press_starts_the_ten_seconds_again() {
    let (_d, mut a) = opened();
    let at = T + LETTERS_HOLD_MS;
    a.apply_at(Action::GbaDown(Btn::Right), at + 5_950);
    // The release is a press too: the ten seconds run from it.
    a.apply_at(Action::GbaUp(Btn::Right), at + 6_000);
    a.tick_ms(at + LETTERS_IDLE_MS + 1_000);
    assert!(
        open(&a),
        "closed ten seconds from opening despite the press"
    );
    a.tick_ms(at + 6_000 + LETTERS_IDLE_MS - 1);
    assert!(open(&a));
    a.tick_ms(at + 6_000 + LETTERS_IDLE_MS);
    assert!(!open(&a));
}

#[test]
fn a_shelf_under_one_letter_never_opens_them() {
    let (_d, mut a) = on_shelf(&["Banjo", "Bomberman", "Bubble Bobble"]);
    a.apply_at(Action::GbaDown(Btn::Right), T);
    a.tick_ms(T + 2 * LETTERS_HOLD_MS);
    assert!(a.letter_picker().is_none());
}

#[test]
fn held_right_steps_along_the_letters_after_a_pause() {
    let (_d, mut a) = opened();
    let at = T + LETTERS_HOLD_MS;
    a.apply_at(Action::GbaDown(Btn::Right), at + 100);
    assert_eq!(a.letter_picker().map(|p| p.lit()), Some('C'));
    a.tick_ms(at + 100 + slot_ui::REPEAT_DELAY_MS);
    assert_eq!(a.letter_picker().map(|p| p.lit()), Some('Z'));
}

#[test]
fn cjk_and_non_latin_carts_share_the_hash_bucket_in_the_picker() {
    let stems = [
        "Advance Wars",
        "Zelda",
        "ゼルダの伝説",
        "ポケットモンスター",
        "메트로이드",
        "Метроид",
    ];
    let (_d, mut a) = on_shelf(&stems);
    a.apply_at(Action::GbaDown(Btn::Right), T);
    a.tick_ms(T + LETTERS_HOLD_MS);
    let picker = a.letter_picker().expect("open at 3 s");
    assert_eq!(picker.letters(), &['#', 'A', 'Z']);
    // Step to '#' and jump to the first non-Latin cart filed under '#'.
    let at = T + LETTERS_HOLD_MS;
    a.apply_at(Action::GbaUp(Btn::Right), at + 50);
    while a.letter_picker().map(|p| p.lit()) != Some('#') {
        a.apply_at(Action::GbaDown(Btn::Left), at + 100);
        a.apply_at(Action::GbaUp(Btn::Left), at + 110);
    }
    a.apply_at(Action::GbaDown(Btn::A), at + 200);
    assert_eq!(
        a.selected_stem().map(slot_store::initial),
        Some('#'),
        "picking '#' did not land on a non-Latin cart"
    );
}
