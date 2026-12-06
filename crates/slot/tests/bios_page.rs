mod common;

use common::{app_booting_at, CLOCK_IS_SET};
use slot::app::{PageModel, Phase};
use slot::bios::{check, State};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, Platform, SlotState};
use slot_ui::QuickRow;

fn card_with(games: &[&str]) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    slot::root::ensure(d.path());
    for g in games {
        std::fs::write(d.path().join("Games").join(g), b"PK").unwrap();
    }
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    d
}

fn press(a: &mut slot::app::App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn states(d: &std::path::Path, platform: Platform) -> Vec<(String, bool, State)> {
    check(d, platform)
        .into_iter()
        .map(|e| (e.name, e.required, e.state))
        .collect()
}

#[test]
fn a_bios_is_missing_present_or_a_file_that_cannot_be_it() {
    let d = card_with(&[]);
    let bios = d.path().join("BIOS");
    assert_eq!(
        states(d.path(), Platform::ColecoVision),
        [("colecovision.rom".into(), true, State::Missing)]
    );
    std::fs::write(bios.join("colecovision.rom"), b"").unwrap();
    assert_eq!(
        states(d.path(), Platform::ColecoVision)[0].2,
        State::Wrong,
        "an empty file passed for a BIOS"
    );
    std::fs::write(bios.join("colecovision.rom"), b"rom").unwrap();
    assert_eq!(
        states(d.path(), Platform::ColecoVision)[0].2,
        State::Present
    );
}

#[test]
fn each_of_a_systems_files_is_its_own_entry() {
    let d = card_with(&[]);
    std::fs::write(d.path().join("BIOS/exec.bin"), b"x").unwrap();
    assert_eq!(
        states(d.path(), Platform::Intellivision),
        [
            ("exec.bin".into(), true, State::Present),
            ("grom.bin".into(), true, State::Missing),
        ]
    );
}

#[test]
fn a_file_that_any_of_its_names_would_do_is_listed_by_the_one_there() {
    let d = card_with(&[]);
    let missing = check(d.path(), Platform::NeoGeoCd);
    assert_eq!(missing[0].name, "neocd_f.rom");
    assert_eq!(missing[0].others, 9);
    assert_eq!(missing[1].others, 1);

    std::fs::create_dir_all(d.path().join("BIOS/neocd")).unwrap();
    std::fs::write(d.path().join("BIOS/neocd/top-sp1.bin"), b"x").unwrap();
    let found = check(d.path(), Platform::NeoGeoCd);
    assert_eq!(found[0].name, "top-sp1.bin");
    assert_eq!(found[0].state, State::Present);
    assert_eq!(found[1].state, State::Missing);
}

#[test]
fn the_neo_geo_bios_may_sit_beside_the_games() {
    let d = card_with(&[]);
    assert_eq!(check(d.path(), Platform::NeoGeo)[0].state, State::Missing);
    std::fs::write(d.path().join("Games/NEOGEO/neogeo.zip"), b"PK").unwrap();
    let e = &check(d.path(), Platform::NeoGeo)[0];
    assert_eq!((e.name.as_str(), e.state), ("neogeo.zip", State::Present));
}

#[test]
fn the_gba_bios_is_optional_and_wrong_unless_it_is_the_real_one() {
    let d = card_with(&[]);
    assert_eq!(
        states(d.path(), Platform::Gba),
        [("gba_bios.bin".into(), false, State::Missing)]
    );
    std::fs::write(d.path().join("BIOS/gba_bios.bin"), vec![0u8; 16 * 1024]).unwrap();
    assert_eq!(states(d.path(), Platform::Gba)[0].2, State::Wrong);
    let mut real = vec![0u8; 16 * 1024];
    real[0] = 0x18;
    std::fs::write(d.path().join("BIOS/gba_bios.bin"), real).unwrap();
    assert_eq!(states(d.path(), Platform::Gba)[0].2, State::Present);
}

#[test]
fn a_system_that_uses_no_bios_has_no_entries() {
    let d = card_with(&[]);
    assert!(check(d.path(), Platform::Nes).is_empty());
}

#[test]
fn the_page_lists_the_systems_on_the_card() {
    let d = card_with(&["COLECO/game.col", "NES/game.nes"]);
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::MAIN.len() {
        if a.quick_menu() == Some(QuickRow::Online) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    for _ in 0..QuickRow::ONLINE.len() {
        if a.quick_menu() == Some(QuickRow::Bios) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::Bios), "no BIOS row");
    press(&mut a, Btn::A);
    let Some(PageModel::List(page)) = a.page_model() else {
        panic!("no BIOS page: {:?}", a.phase());
    };
    let rows: Vec<(&str, &str)> = page
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.detail.as_str()))
        .collect();
    assert_eq!(rows, [("ColecoVision: colecovision.rom", "Missing")]);
    assert_eq!(page.status, "1 required BIOS file short");
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::Bios));
    assert!(!matches!(a.phase(), Phase::Bios { .. }));
}
