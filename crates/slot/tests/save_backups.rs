use slot::persist;
use slot::save_backups::{dir_of, keep, list, restore, Picker, Step, KEEP};
use slot_input::{Action, Btn};
use slot_store::{Core, Platform, StateRing};

const P: Platform = Platform::Gba;

fn root() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn a_save_is_copied_into_a_hidden_folder() {
    let d = root();
    keep(d.path(), P, "Game", b"save one");
    let found = list(d.path(), P, "Game");
    assert_eq!(found.len(), 1);
    assert_eq!(std::fs::read(&found[0].path).unwrap(), b"save one");
    assert_eq!(found[0].path.parent().unwrap(), dir_of(d.path(), P));
    assert!(slot_store::is_hidden(&dir_of(d.path(), P)));
}

#[test]
fn the_same_save_again_is_not_copied() {
    let d = root();
    keep(d.path(), P, "Game", b"same");
    keep(d.path(), P, "Game", b"same");
    assert_eq!(list(d.path(), P, "Game").len(), 1);
    keep(d.path(), P, "Game", b"different");
    keep(d.path(), P, "Game", b"different");
    assert_eq!(list(d.path(), P, "Game").len(), 2);
}

#[test]
fn an_empty_save_is_not_kept() {
    let d = root();
    keep(d.path(), P, "Game", b"");
    assert!(list(d.path(), P, "Game").is_empty());
}

#[test]
fn only_the_newest_five_stay_and_they_come_newest_first() {
    let d = root();
    for n in 0..KEEP + 3 {
        keep(d.path(), P, "Game", format!("save {n}").as_bytes());
    }
    let found = list(d.path(), P, "Game");
    assert_eq!(found.len(), KEEP);
    let texts: Vec<_> = found
        .iter()
        .map(|b| String::from_utf8(std::fs::read(&b.path).unwrap()).unwrap())
        .collect();
    let want: Vec<_> = (3..KEEP + 3).rev().map(|n| format!("save {n}")).collect();
    assert_eq!(texts, want);
}

#[test]
fn games_do_not_share_backups_even_when_one_name_starts_with_the_other() {
    let d = root();
    keep(d.path(), P, "Game", b"a");
    keep(d.path(), P, "Game.Two", b"b");
    keep(d.path(), P, "Game", b"c");
    assert_eq!(list(d.path(), P, "Game").len(), 2);
    assert_eq!(list(d.path(), P, "Game.Two").len(), 1);
    for _ in 0..KEEP + 2 {
        keep(d.path(), P, "Game", &rand_bytes());
    }
    assert_eq!(list(d.path(), P, "Game.Two").len(), 1);
}

fn rand_bytes() -> Vec<u8> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    N.fetch_add(1, Ordering::Relaxed).to_le_bytes().to_vec()
}

#[test]
fn backups_do_not_disturb_the_saves_the_scanners_read() {
    let d = root();
    std::fs::create_dir_all(d.path().join("Saves").join(P.dir_name())).unwrap();
    keep(d.path(), P, "Game", b"old");
    // The save in the system's folder is what is read and synced; the folder of copies is
    // not a save of any game, and its name is hidden.
    assert_eq!(persist::read_sav(d.path(), P, "Game").unwrap(), None);
    assert_eq!(persist::sav_file(d.path(), P, "Game"), None);
    let saves = d.path().join("Saves").join(P.dir_name());
    let visible: Vec<_> = std::fs::read_dir(&saves)
        .unwrap()
        .flatten()
        .filter(|e| !slot_store::is_hidden(&e.path()))
        .collect();
    assert!(visible.is_empty());
}

#[test]
fn restoring_keeps_what_was_there_replaces_it_and_sets_the_resume_state_aside() {
    let d = root();
    keep(d.path(), P, "Game", b"good old save");
    persist::write_sav(d.path(), P, "Game", b"broken").unwrap();
    let ring = StateRing::new(d.path(), P, Core::Mgba, "Game");
    ring.write_resume(b"state with the broken save in it")
        .unwrap();
    let backup = list(d.path(), P, "Game").remove(0);
    restore(d.path(), P, Core::Mgba, "Game", &backup).unwrap();
    assert_eq!(
        persist::read_sav(d.path(), P, "Game").unwrap().unwrap(),
        b"good old save"
    );
    assert_eq!(ring.read_resume().unwrap(), None);
    let texts: Vec<_> = list(d.path(), P, "Game")
        .iter()
        .map(|b| std::fs::read(&b.path).unwrap())
        .collect();
    assert_eq!(texts, [b"broken".to_vec(), b"good old save".to_vec()]);
}

#[test]
fn the_page_asks_before_it_restores() {
    let d = root();
    keep(d.path(), P, "Game", b"one");
    keep(d.path(), P, "Game", b"two");
    let entries = list(d.path(), P, "Game");
    let mut p = Picker::new(entries.clone());
    assert_eq!(p.page(0).rows.len(), 2);
    assert_eq!(p.input(Action::GbaDown(Btn::Down)), Step::Stay);
    assert_eq!(p.input(Action::GbaDown(Btn::A)), Step::Stay);
    assert!(p.page(0).status.contains("Replace"));
    // B takes the question back before it closes the page.
    assert_eq!(p.input(Action::GbaDown(Btn::B)), Step::Stay);
    assert!(!p.page(0).status.contains("Replace"));
    assert_eq!(p.input(Action::GbaDown(Btn::A)), Step::Stay);
    assert_eq!(
        p.input(Action::GbaDown(Btn::A)),
        Step::Restore(entries[1].clone())
    );
    let mut p = Picker::new(entries);
    assert_eq!(p.input(Action::GbaDown(Btn::B)), Step::Close);
}

#[test]
fn moving_the_cursor_withdraws_the_question() {
    let d = root();
    keep(d.path(), P, "Game", b"one");
    keep(d.path(), P, "Game", b"two");
    let mut p = Picker::new(list(d.path(), P, "Game"));
    p.input(Action::GbaDown(Btn::A));
    p.input(Action::GbaDown(Btn::Down));
    assert_eq!(p.input(Action::GbaDown(Btn::A)), Step::Stay);
}

#[test]
fn rows_say_when_in_the_players_time() {
    let d = root();
    keep(d.path(), P, "Game", b"one");
    let p = Picker::new(list(d.path(), P, "Game"));
    let utc = p.page(0).rows[0].label.clone();
    let later = p.page(3600).rows[0].label.clone();
    assert_ne!(utc, later);
    assert_eq!(utc.len(), 17);
}
