mod common;

use common::tmp_root;
use slot_store::{hidden_key, read_slot_state, write_slot_state, HiddenGames, SlotState};
use std::path::Path;

#[test]
fn nothing_is_hidden_without_a_file() {
    let d = tmp_root();
    let h = HiddenGames::read(d.path());
    assert!(h.is_empty());
    assert!(!h.contains("Games/GBA/Emerald.gba"));
}

#[test]
fn comments_and_blank_lines_are_not_games() {
    let h = HiddenGames::parse(
        "# the second disc\n\n  Games/PSX/Game (Disc 2).cue  \r\n#Games/GBA/A.gba\n",
    );
    assert!(h.contains("Games/PSX/Game (Disc 2).cue"));
    assert!(!h.contains("Games/GBA/A.gba"));
    assert!(!h.contains("# the second disc"));
    assert!(!h.is_empty());
    assert!(HiddenGames::parse("# only a note\n\n").is_empty());
}

#[test]
fn hiding_twice_brings_the_game_back_and_keeps_the_notes() {
    let d = tmp_root();
    let mut h = HiddenGames::parse("# mine\nGames/GBA/A B.gba\n");
    assert!(h.toggle("Games/GBA/C.gba"));
    h.write(d.path()).unwrap();
    let text = std::fs::read_to_string(d.path().join("Config/hidden.txt")).unwrap();
    assert_eq!(text, "# mine\nGames/GBA/A B.gba\nGames/GBA/C.gba\n");

    let mut h = HiddenGames::read(d.path());
    assert!(h.contains("Games/GBA/A B.gba"));
    assert!(!h.toggle("Games/GBA/A B.gba"));
    h.write(d.path()).unwrap();
    let text = std::fs::read_to_string(d.path().join("Config/hidden.txt")).unwrap();
    assert_eq!(text, "# mine\nGames/GBA/C.gba\n");
}

#[test]
fn a_path_is_written_from_the_root_of_the_card() {
    let root = Path::new("/card");
    assert_eq!(
        hidden_key(root, &root.join("Games").join("GBA").join("My Game.gba")).as_deref(),
        Some("Games/GBA/My Game.gba")
    );
    assert_eq!(hidden_key(root, Path::new("/elsewhere/x.gba")), None);
}

#[test]
fn show_hidden_survives_a_restart() {
    let d = tmp_root();
    assert!(!SlotState::default().show_hidden);
    let s = SlotState {
        clock_set: true,
        show_hidden: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &s).unwrap();
    assert!(read_slot_state(d.path()).show_hidden);
}
