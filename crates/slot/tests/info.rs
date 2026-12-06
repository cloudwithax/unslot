mod common;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use common::tmp_root_with_carts;
use slot::app::{App, PageModel, Phase};
use slot::info::{self, GameInfo};
use slot::scrape::{Fetch, Scraper, SS_CONF};
use slot_input::{Action, Btn};
use slot_store::Platform;

/// A `jeuInfos` answer as ScreenScraper words one: several languages and regions, HTML in the
/// text, a genre named in only one language.
const ANSWER: &str = r#"{"response":{"jeu":{"id":"1",
"synopsis":[
 {"langue":"fr","text":"Un plombier &amp; son frère."},
 {"langue":"en","text":"A plumber &amp; his brother&#39;s quest, 2 &lt; 3 &quot;ok&quot;.\nSecond paragraph&#x21;"},
 {"langue":"de","text":"Ein Klempner."}],
"dates":[{"region":"jp","text":"1990-11-21"},{"region":"us","text":"1991-08-23"},{"region":"eu","text":"1992"}],
"genres":[
 {"id":"1","noms":[{"langue":"fr","text":"Plateforme"},{"langue":"en","text":"Platform"}]},
 {"id":"2","noms":[{"langue":"en","text":"Action"}]}],
"developpeur":{"id":"3","text":"Nintendo EAD"},
"editeur":{"id":"4","text":"Nintendo &amp; Co"},
"joueurs":{"text":"1-2"}}}}"#;

#[test]
fn the_answer_is_read_in_the_default_language_and_region() {
    let got = info::from_screenscraper(ANSWER, None).unwrap();
    assert_eq!(got.year, "1991");
    assert_eq!(got.genre, "Platform, Action");
    assert_eq!(got.developer, "Nintendo EAD");
    assert_eq!(got.publisher, "Nintendo & Co");
    assert_eq!(got.players, "1-2");
    assert_eq!(
        got.synopsis,
        "A plumber & his brother's quest, 2 < 3 \"ok\".\nSecond paragraph!"
    );
}

#[test]
fn the_players_region_picks_the_language_and_date() {
    let got = info::from_screenscraper(ANSWER, Some("fr, de")).unwrap();
    assert_eq!(got.synopsis, "Un plombier & son frère.");
    assert_eq!(got.genre, "Plateforme, Action");
    assert_eq!(got.year, "1991");
    // Japan has a date but no Japanese text: English fills in.
    let jp = info::from_screenscraper(ANSWER, Some("jp")).unwrap();
    assert_eq!(jp.year, "1990");
    assert!(jp.synopsis.starts_with("A plumber"));
    let de = info::from_screenscraper(ANSWER, Some("de")).unwrap();
    assert_eq!(de.synopsis, "Ein Klempner.");
}

#[test]
fn missing_fields_and_other_answers_are_not_info() {
    let only = r#"{"response":{"jeu":{"synopsis":[{"langue":"es","text":"Solo esto."}]}}}"#;
    let got = info::from_screenscraper(only, None).unwrap();
    assert_eq!(got.synopsis, "Solo esto.");
    assert_eq!(
        (got.year.as_str(), got.genre.as_str(), got.players.as_str()),
        ("", "", "")
    );
    assert_eq!(
        info::from_screenscraper(r#"{"response":{"jeu":{"id":"2"}}}"#, None),
        None
    );
    assert_eq!(
        info::from_screenscraper("Erreur : Jeu non trouvée", None),
        None
    );
    assert_eq!(info::from_screenscraper(r#"{"response":{}}"#, None), None);
}

#[test]
fn a_games_file_round_trips() {
    let d = tempfile::tempdir().unwrap();
    let want = GameInfo {
        year: "1991".into(),
        genre: "Platform".into(),
        developer: "Nintendo".into(),
        publisher: String::new(),
        players: "1-2".into(),
        synopsis: "Line one.\nLine two = still the synopsis.\n\nLine four.".into(),
    };
    assert!(!info::asked(d.path(), Platform::Gba, "Game"));
    info::write(d.path(), Platform::Gba, "Game", &want).unwrap();
    assert_eq!(info::read(d.path(), Platform::Gba, "Game"), Some(want));
    // A game ScreenScraper knew nothing of is written down as asked, with nothing to show.
    info::write(d.path(), Platform::Gba, "Other", &GameInfo::default()).unwrap();
    assert!(info::asked(d.path(), Platform::Gba, "Other"));
    assert_eq!(info::read(d.path(), Platform::Gba, "Other"), None);
}

#[test]
fn the_shelf_and_clear_all_art_leave_info_alone() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let full = GameInfo {
        synopsis: "Words.".into(),
        ..GameInfo::default()
    };
    info::write(d.path(), Platform::Gba, "Emerald", &full).unwrap();
    // A stray text file beside the labels is no label either.
    let labels = d.path().join("Labels/GBA");
    std::fs::write(labels.join("Emerald.txt"), "year=1999\n").unwrap();
    let carts = slot_store::scan(d.path()).unwrap();
    assert!(carts.iter().all(|c| c.label.is_none()));
    std::fs::write(labels.join("Emerald.png"), b"\x89PNG").unwrap();
    assert_eq!(slot::scrape::clear(d.path()), 1);
    assert!(info::read(d.path(), Platform::Gba, "Emerald").is_some());
}

/// ScreenScraper's answer for every game, and a note of anything else asked for.
struct Answers(Arc<Mutex<Vec<String>>>, Option<&'static str>);
impl Fetch for Answers {
    fn get(&mut self, url: &str) -> Result<Option<Vec<u8>>, String> {
        if url.contains("jeuInfos") {
            return Ok(self.1.map(|a| a.as_bytes().to_vec()));
        }
        self.0.lock().unwrap().push(url.to_string());
        Ok(None)
    }
}

fn run(root: &std::path::Path, answer: Option<&'static str>) -> Vec<String> {
    let asked = Arc::new(Mutex::new(Vec::new()));
    let s = Scraper::spawn(Box::new(Answers(asked.clone(), answer)), root);
    s.fetch(slot_store::scan(root).unwrap());
    let start = Instant::now();
    while s.view().running || s.view().done == 0 {
        assert!(start.elapsed() < Duration::from_secs(10), "never finished");
        std::thread::sleep(Duration::from_millis(5));
    }
    let asked = asked.lock().unwrap().clone();
    asked
}

#[test]
fn a_game_with_a_label_gets_its_info_and_keeps_its_label() {
    let d = tmp_root_with_carts(&["Emerald", "Unknown"]);
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    std::fs::write(d.path().join(SS_CONF), "devid=d\ndevpassword=p\n").unwrap();
    let labels = d.path().join("Labels/GBA");
    std::fs::create_dir_all(&labels).unwrap();
    for stem in ["Emerald", "Unknown"] {
        std::fs::write(labels.join(format!("{stem}.png")), b"my label").unwrap();
    }
    let other = run(d.path(), Some(ANSWER));
    assert!(other.is_empty(), "art was asked for: {other:?}");
    assert_eq!(
        std::fs::read(labels.join("Emerald.png")).unwrap(),
        b"my label"
    );
    let got = info::read(d.path(), Platform::Gba, "Emerald").unwrap();
    assert_eq!(got.developer, "Nintendo EAD");
    // A game it does not know is marked as asked.
    std::fs::remove_dir_all(labels.join(info::DIR)).unwrap();
    run(d.path(), None);
    assert!(info::asked(d.path(), Platform::Gba, "Unknown"));
    assert_eq!(info::read(d.path(), Platform::Gba, "Unknown"), None);
}

#[test]
fn the_info_page_is_cut_into_pages_that_fit() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let cart = slot_store::scan(d.path()).unwrap().remove(0);
    let long = "A long tale of a small cartridge. ".repeat(60);
    let got = GameInfo {
        year: "2004".into(),
        genre: "RPG".into(),
        developer: "Game Freak".into(),
        publisher: "Nintendo".into(),
        players: "1-4".into(),
        synopsis: long,
    };
    let (first, pages) = info::page(&cart, Some(&got), 5400, 0);
    assert!(pages > 1);
    assert!(first.lines.len() <= slot_ui::TEXT_LINES);
    assert!(
        first.lines.iter().any(|l| l.contains("Played 1h 30m")),
        "{:?}",
        first.lines
    );
    assert!(first.lines.iter().any(|l| l.contains("2004")));
    let (last, _) = info::page(&cart, Some(&got), 5400, 99);
    assert_eq!(last.status, format!("Page {pages} of {pages}"));
    let face = last.face();
    assert_eq!(face.rgba.len(), (face.w * face.h * 4) as usize);
    let (bare, one) = info::page(&cart, None, 0, 0);
    assert_eq!(one, 1);
    assert!(bare.lines.iter().any(|l| l.starts_with("No info")));
}

#[test]
fn b_on_the_shelf_opens_info_and_b_closes_it() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    info::write(
        d.path(),
        Platform::Gba,
        "Emerald",
        &GameInfo {
            synopsis: "A fine game.".into(),
            ..GameInfo::default()
        },
    )
    .unwrap();
    slot_store::write_slot_state(
        d.path(),
        &slot_store::SlotState {
            clock_set: true,
            ..slot_store::SlotState::default()
        },
    )
    .unwrap();
    let mut a = App::boot(d.path());
    for _ in 0..8 {
        if a.shelf_platform_name() == Some("GBA") {
            break;
        }
        a.apply(Action::GbaDown(Btn::R1));
    }
    a.apply(Action::GbaDown(Btn::B));
    a.apply(Action::GbaUp(Btn::B));
    assert!(matches!(a.phase(), Phase::Info { .. }));
    let Some(PageModel::Text(page)) = a.page_model() else {
        panic!("no text page");
    };
    assert!(page.lines.iter().any(|l| l.contains("A fine game.")));
    a.apply(Action::GbaDown(Btn::B));
    assert!(matches!(a.phase(), Phase::Shelf));
}
