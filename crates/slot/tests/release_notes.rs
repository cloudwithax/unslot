//! What's new: a release's markdown as plain text, kept when the update is downloaded, and shown
//! once when that version first starts.

mod common;

use std::time::{Duration, Instant};

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, PageModel, Phase};
use slot::release_notes::{self, plain};
use slot::update::{self, SimUpdates};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, SlotState};
use slot_ui::QuickRow;

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

#[test]
fn an_arrow_between_steps_is_kept_as_one_the_font_has() {
    assert_eq!(plain("Open Settings → **Power**"), "Open Settings > Power");
}

#[test]
fn headings_bullets_and_emphasis_lose_their_marks() {
    let md = "# unslot v2.21.0\n\n## Added\n\n* **Time zone** under `Date & Time`\n- Nested\n  - _deeper_ one\n1. First\n\n> A quote\n";
    assert_eq!(
        plain(md),
        "unslot v2.21.0\n\nAdded\n\n- Time zone under Date & Time\n- Nested\n  - _deeper_ one\n1. First\n\nA quote"
    );
}

#[test]
fn links_keep_their_words_and_images_comments_and_html_go() {
    let md = "See [the guide](https://unslot.clxud.dev/docs) now.\n\
              ![screenshot](https://x/y.png)\n\
              <!-- hidden\nacross lines -->\n\
              <details><summary>More</summary>\nbody\n</details>\n\
              Visit <https://unslot.clxud.dev>\n\
              [![badge](https://b/i.svg)](https://b)\n\
              A [nested [one]](https://n) link";
    assert_eq!(
        plain(md),
        "See the guide now.\n\nMore\nbody\nVisit https://unslot.clxud.dev\n\nA nested [one] link"
    );
}

#[test]
fn rules_tables_fences_and_line_endings_read_plainly() {
    let md = "Intro\r\n\r\n---\r\n\r\n| System | Fixed |\r\n|---|---|\r\n| PSP | yes |\r\n\r\n```\r\ncargo build\r\n```\r\n\r\n\r\n\r\nEnd  \r\n";
    assert_eq!(
        plain(md),
        "Intro\n\nSystem  Fixed\nPSP  yes\n\ncargo build\n\nEnd"
    );
}

#[test]
fn emoji_the_font_cannot_draw_are_dropped() {
    assert_eq!(
        plain("## 🎮 Games\n- ✨ Faster\u{fe0f}"),
        "Games\n\n- Faster"
    );
}

#[test]
fn nothing_but_markup_is_nothing() {
    assert_eq!(plain("<!-- only a comment -->\n\n![i](x)\n"), "");
    assert_eq!(plain(""), "");
}

#[test]
fn a_github_body_comes_through_its_json_escapes() {
    let json = r###"{"tag_name": "v2.21.0", "body": "## Fixed\r\n\r\n- Café 🚀 \"quoted\"", "assets": []}"###;
    let release = update::parse_release(json).expect("a release");
    assert_eq!(release.body, "## Fixed\r\n\r\n- Café \u{1F680} \"quoted\"");
    assert_eq!(plain(&release.body), "Fixed\n\n- Café \"quoted\"");
    let none = update::parse_release(r#"{"tag_name": "v1", "body": null, "assets": []}"#).unwrap();
    assert_eq!(none.body, "");
}

#[test]
fn notes_are_kept_for_the_version_they_are_of() {
    let d = tempfile::tempdir().unwrap();
    assert_eq!(release_notes::cached(d.path()), None);
    release_notes::cache(d.path(), "v2.21.0", "## Added\n- A thing\n").unwrap();
    assert_eq!(
        release_notes::cached(d.path()),
        Some(("v2.21.0".into(), "## Added\n- A thing\n".into()))
    );
    release_notes::cache(d.path(), "v2.22.0", "Newer").unwrap();
    assert_eq!(release_notes::cached(d.path()).unwrap().0, "v2.22.0");
}

fn install(d: &tempfile::TempDir, version: &str) {
    std::fs::create_dir_all(d.path().join("System")).unwrap();
    std::fs::write(d.path().join("System/version"), format!("{version}\n")).unwrap();
}

#[test]
fn notes_are_due_once_when_the_version_they_are_of_has_started() {
    let d = tmp_root_with_carts(&["Emerald"]);
    install(&d, "v2.21.0");
    assert_eq!(
        release_notes::due(d.path()),
        None,
        "none kept, as for a pack put in by hand"
    );

    release_notes::cache(d.path(), "v2.21.0", "- A thing").unwrap();
    assert_eq!(
        release_notes::due(d.path()),
        Some(("v2.21.0".into(), "- A thing".into()))
    );
    release_notes::mark_shown(d.path(), "v2.21.0");
    assert_eq!(release_notes::due(d.path()), None, "shown twice");

    // The next release's notes, downloaded but not yet the version that runs.
    release_notes::cache(d.path(), "v2.22.0", "- Another").unwrap();
    assert_eq!(
        release_notes::due(d.path()),
        None,
        "shown before it was installed"
    );
    install(&d, "2.22.0");
    assert_eq!(
        release_notes::due(d.path()).map(|d| d.0),
        Some("v2.22.0".into()),
        "a version with or without its v is the same one"
    );

    release_notes::cache(d.path(), "v2.22.0", "  \n").unwrap();
    assert_eq!(
        release_notes::due(d.path()),
        None,
        "empty notes are not worth a page"
    );
}

fn text_of(a: &App) -> slot_ui::TextPage {
    match a.page_model() {
        Some(PageModel::Text(t)) => t,
        other => panic!("not on a text page: {other:?}"),
    }
}

#[test]
fn the_new_version_shows_its_notes_once_at_its_first_start() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    install(&d, "v2.21.0");
    release_notes::cache(d.path(), "v2.21.0", "## Added\n\n- **Time zone**").unwrap();

    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    let page = text_of(&a);
    assert_eq!(page.title, "What's new in v2.21.0");
    assert_eq!(
        page.lines.iter().map(String::as_str).collect::<Vec<_>>(),
        ["Added", "", "- Time zone"]
    );
    press(&mut a, Btn::B);
    assert!(a.page_model().is_none(), "B did not close it");
    assert!(matches!(a.phase(), Phase::Shelf));

    let (b, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert!(b.page_model().is_none(), "shown on the second start");
}

#[test]
fn a_start_with_no_notes_kept_goes_straight_to_the_shelf() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    install(&d, "v2.21.0");
    let (a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert!(a.page_model().is_none());
}

#[test]
fn the_updates_page_reads_the_notes_of_a_release_and_downloading_keeps_them() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    install(&d, "v2.0.0");
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.apply(Action::QuickMenu);
    while a.quick_menu() != Some(QuickRow::Online) {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    while a.quick_menu() != Some(QuickRow::Updates) {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut now = 0;
    while a.updates_view().unslot.notes.is_none() && Instant::now() < deadline {
        now += 16;
        a.tick_ms(now);
        std::thread::sleep(Duration::from_millis(5));
    }
    let has_notes_legend = |a: &App| match a.page_model() {
        Some(PageModel::List(l)) => l.legends.iter().any(|l| l.label == "What's New"),
        _ => false,
    };
    assert!(
        has_notes_legend(&a),
        "no What's New on an update with notes"
    );

    press(&mut a, Btn::X);
    let page = text_of(&a);
    assert_eq!(page.title, format!("What's new in {}", SimUpdates::UNSLOT));
    assert_eq!(page.lines, ["Fixed", "", "- A pretend release"]);
    press(&mut a, Btn::B);
    assert!(
        matches!(a.phase(), Phase::Updates { .. }),
        "B left the Updates page"
    );
    assert!(a
        .page_model()
        .is_some_and(|m| matches!(m, PageModel::List(_))));

    // Downloading keeps the notes for the first start of that version.
    press(&mut a, Btn::A);
    let deadline = Instant::now() + Duration::from_secs(5);
    while release_notes::cached(d.path()).is_none() && Instant::now() < deadline {
        now += 16;
        a.tick_ms(now);
        std::thread::sleep(Duration::from_millis(5));
    }
    let (tag, notes) = release_notes::cached(d.path()).expect("notes kept on download");
    assert_eq!(tag, SimUpdates::UNSLOT);
    assert!(notes.contains("pretend"), "{notes:?}");
}

#[test]
fn long_notes_scroll_by_line_and_by_page() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    install(&d, "v3.0.0");
    let long: String = (1..=60).map(|n| format!("- Line {n}\n")).collect();
    release_notes::cache(d.path(), "v3.0.0", &long).unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    let first = text_of(&a);
    assert_eq!(first.lines[0], "- Line 1");
    assert_eq!(first.status, "0%");
    press(&mut a, Btn::Down);
    assert_eq!(text_of(&a).lines[0], "- Line 2");
    press(&mut a, Btn::R1);
    assert!(text_of(&a).lines[0].starts_with("- Line "));
    assert_ne!(text_of(&a).lines[0], "- Line 2");
    for _ in 0..10 {
        press(&mut a, Btn::R1);
    }
    let end = text_of(&a);
    assert_eq!(end.status, "100%");
    assert_eq!(end.lines.last().map(String::as_str), Some("- Line 60"));
    press(&mut a, Btn::Up);
    assert_ne!(text_of(&a).status, "100%");
}
