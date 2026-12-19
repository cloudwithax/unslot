mod common;

use common::{app_playing_in, tmp_root_with_carts};
use slot::app::{App, PageModel};
use slot::cheats::{self, Cheat};
use slot_input::{Action, Btn};
use slot_store::Platform;
use slot_ui::{ListPage, QuickRow};

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn page(a: &App) -> ListPage {
    match a.page_model() {
        Some(PageModel::List(page)) => page,
        _ => panic!("no list page is open"),
    }
}

fn cheat(desc: &str, code: &str, enabled: bool) -> Cheat {
    Cheat {
        desc: desc.into(),
        code: code.into(),
        enabled,
    }
}

#[test]
fn a_cht_file_is_read_with_its_quotes_its_flags_and_its_gaps() {
    let text = "cheats = 5\n\
        # a comment\n\
        cheat0_desc = \"Infinite Lives\"\n\
        cheat0_code = \"7E0DBE05+7E0DBF05\"\n\
        cheat0_enable = false\n\
        cheat1_desc = Unquoted Name\n\
        cheat1_code = 7E0DC099\n\
        cheat1_enable = true\n\
        cheat2_code = \"AAAA-BBBB\"\n\
        cheat3_desc = \"Memory only\"\n\
        cheat3_address = \"12\"\n\
        cheat3_handler = \"1\"\n\
        cheat4_desc = \"Empty code\"\n\
        cheat4_code = \"\"\n";
    assert_eq!(
        cheats::parse(text),
        vec![
            cheat("Infinite Lives", "7E0DBE05+7E0DBF05", false),
            cheat("Unquoted Name", "7E0DC099", true),
            cheat("Cheat 3", "AAAA-BBBB", false),
        ]
    );
}

#[test]
fn a_file_with_no_cheats_in_it_gives_none() {
    assert!(cheats::parse("").is_empty());
    assert!(cheats::parse("cheats = 0\nnonsense\ncheatx_code = 1\n").is_empty());
}

#[test]
fn cheats_come_in_the_order_of_the_files_numbers() {
    let text =
        "cheat1_desc = \"B\"\ncheat1_code = \"2\"\ncheat0_desc = \"A\"\ncheat0_code = \"1\"\n";
    let got = cheats::parse(text);
    assert_eq!(got[0].desc, "A");
    assert_eq!(got[1].desc, "B");
}

fn put(root: &std::path::Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

#[test]
fn a_games_file_is_found_by_its_name_and_loosely_without_its_tags() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    put(root, "Cheats/SNES/Chrono Trigger (USA).cht", "");
    put(root, "Cheats/SNES/Other Game.cht", "");
    let snes = Platform::Snes;
    assert!(cheats::find(root, snes, "Chrono Trigger (USA)").is_some());
    assert!(cheats::find(root, snes, "Chrono Trigger (Europe) [!]").is_some());
    assert!(cheats::find(root, snes, "Chrono Trigger Plus").is_none());
    assert!(cheats::find(root, snes, "Missing").is_none());
    assert!(cheats::find(root, Platform::Gba, "Chrono Trigger (USA)").is_none());
}

#[test]
fn which_cheats_are_on_is_kept_per_game_and_beats_the_files_own_flags() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path();
    put(
        root,
        "Cheats/GBA/Emerald.cht",
        "cheat0_desc = \"A\"\ncheat0_code = \"1\"\ncheat0_enable = true\n\
         cheat1_desc = \"B\"\ncheat1_code = \"2\"\n",
    );
    let gba = Platform::Gba;
    let fresh = cheats::load(root, gba, "Emerald");
    assert_eq!(
        fresh.iter().map(|c| c.enabled).collect::<Vec<_>>(),
        [true, false],
        "nothing chosen yet: the file's own flags"
    );

    let mut chosen = fresh;
    chosen[0].enabled = false;
    chosen[1].enabled = true;
    cheats::write_enabled(root, gba, "Emerald", &chosen);
    assert!(root.join("Config/Cheats/GBA/Emerald.txt").is_file());
    let back = cheats::load(root, gba, "Emerald");
    assert_eq!(
        back.iter().map(|c| c.enabled).collect::<Vec<_>>(),
        [false, true]
    );
    assert_eq!(
        cheats::for_core(&back),
        vec![(false, "1".to_string()), (true, "2".to_string())]
    );

    // Everything off is a choice too, not a return to the file's flags.
    chosen[1].enabled = false;
    cheats::write_enabled(root, gba, "Emerald", &chosen);
    assert!(cheats::load(root, gba, "Emerald")
        .iter()
        .all(|c| !c.enabled));
    assert!(cheats::load(root, gba, "Fusion").is_empty());
}

fn playing() -> (tempfile::TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let a = app_playing_in(d.path(), "Emerald");
    (d, a)
}

#[test]
fn the_cheats_row_is_in_the_top_menu_and_explains_how_when_empty() {
    let (_d, mut a) = playing();
    // Always shown in the top-level in-game menu (even with no cheats), unless hardcore.
    assert!(!a.in_game_hidden().contains(&QuickRow::Cheats));
    a.apply(Action::QuickMenu);
    for _ in 0..8 {
        if a.in_game_menu() == Some(QuickRow::Cheats) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.in_game_menu(), Some(QuickRow::Cheats));
    press(&mut a, Btn::A);
    assert!(a.game_page_open());
    match a.page_model() {
        Some(PageModel::Text(p)) => {
            assert_eq!(p.title, "Cheats");
            let joined = p.lines.join("\n");
            assert!(joined.contains("Cheats/GBA/"), "got: {joined}");
            assert!(joined.contains(".cht"), "got: {joined}");
        }
        other => panic!("expected TextPage instructions, got {other:?}"),
    }
    press(&mut a, Btn::B);
    assert!(!a.game_page_open());
    assert_eq!(a.in_game_menu(), Some(QuickRow::Cheats));

    a.set_hardcore_game(true);
    assert!(a.in_game_hidden().contains(&QuickRow::Cheats));
    assert!(!a.hidden_rows().is_empty() && a.hidden_rows().contains(&QuickRow::Cheats));
}

#[test]
fn the_cheats_page_lists_each_and_a_toggle_reaches_the_core_and_the_card() {
    let (_d, mut a) = playing();
    a.set_cheats(vec![cheat("Lives", "1", false), cheat("Money", "2", true)]);
    a.apply(Action::QuickMenu);
    for _ in 0..8 {
        if a.in_game_menu() == Some(QuickRow::Cheats) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.in_game_menu(), Some(QuickRow::Cheats));
    press(&mut a, Btn::A);
    let p = page(&a);
    assert_eq!(p.title, "Cheats");
    assert_eq!(
        p.rows
            .iter()
            .map(|r| (r.label.as_str(), r.detail.as_str()))
            .collect::<Vec<_>>(),
        [("Lives", "Off"), ("Money", "On")]
    );
    assert!(a.game_page_open());
    assert!(a.take_cheats_changed().is_none());

    press(&mut a, Btn::A);
    let changed = a.take_cheats_changed().expect("a toggle is reported");
    assert!(changed[0].enabled && changed[1].enabled);
    assert_eq!(page(&a).rows[0].detail, "On");

    press(&mut a, Btn::Down);
    press(&mut a, Btn::Right);
    assert!(!a.take_cheats_changed().unwrap()[1].enabled);

    // X disables all remaining active cheats at once.
    press(&mut a, Btn::X);
    let all_off = a.take_cheats_changed().expect("all off is reported");
    assert!(all_off.iter().all(|c| !c.enabled));

    press(&mut a, Btn::B);
    assert!(!a.game_page_open());
    assert_eq!(a.in_game_menu(), Some(QuickRow::Cheats));
}
