//! The time zone: the zones listed from a zoneinfo folder, set through a `timedatectl`, and the
//! row that is not there on a BaseOS without one. The folder and the script are stand-ins.

mod common;

use std::path::{Path, PathBuf};

use common::{app_booting_at, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, PageModel};
use slot::timezone::{self, TimeZone};
use slot_input::{Action, Btn};
use slot_store::{write_slot_state, SlotState};
use slot_ui::{ListPage, QuickRow};
use tempfile::TempDir;

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn list(a: &App) -> ListPage {
    match a.page_model() {
        Some(PageModel::List(list)) => list,
        other => panic!("not a list: {other:?}"),
    }
}

fn labels(a: &App) -> Vec<String> {
    list(a).rows.into_iter().map(|r| r.label).collect()
}

/// A card whose clock is set, so it starts on the shelf.
fn booted(d: &TempDir) -> App {
    let set = SlotState {
        clock_set: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &set).expect("write slot.state");
    app_booting_at(d.path(), CLOCK_IS_SET).0
}

fn zone_file(info: &Path, name: &str) {
    let path = info.join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b"TZif2\0\0\0\0").unwrap();
}

/// A zoneinfo folder with what the real one has that should and should not be listed, and a
/// `timedatectl` that keeps its zone in a file.
struct Fake {
    dir: TempDir,
}

impl Fake {
    fn new() -> Fake {
        let dir = tempfile::tempdir().unwrap();
        let info = dir.path().join("zoneinfo");
        for name in [
            "Africa/Cairo",
            "America/New_York",
            "America/Chicago",
            "America/Argentina/Buenos_Aires",
            "America/Indiana/Indianapolis",
            "Asia/Tokyo",
            "Etc/UTC",
            "UTC",
            // Old names, the fixed offsets and the copies, which are not for picking.
            "US/Eastern",
            "EST",
            "Etc/GMT+5",
            "posix/America/New_York",
            "right/America/New_York",
        ] {
            zone_file(&info, name);
        }
        // Files in a region that are not zones.
        std::fs::write(info.join("America/README"), "not a zone").unwrap();
        std::fs::write(info.join("tzdata.zi"), "# version").unwrap();
        std::fs::write(info.join("zone.tab"), "XX\t+0000").unwrap();
        let script = dir.path().join("timedatectl");
        std::fs::write(
            &script,
            format!(
                "#!/bin/sh\nstore='{}'\ncase \"$1\" in\n  show) cat \"$store\" ;;\n  set-timezone) [ \"$2\" = Broken/Zone ] && {{ echo 'no write access' >&2; exit 1; }}; echo \"$2\" > \"$store\" ;;\n  *) exit 2 ;;\nesac\n",
                dir.path().join("zone").display()
            ),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        std::fs::write(dir.path().join("zone"), "Etc/UTC\n").unwrap();
        Fake { dir }
    }

    fn zone(&self) -> TimeZone {
        TimeZone::new(
            self.dir.path().join("timedatectl"),
            self.dir.path().join("zoneinfo"),
        )
    }

    fn stored(&self) -> String {
        std::fs::read_to_string(self.dir.path().join("zone"))
            .unwrap()
            .trim()
            .to_string()
    }
}

#[test]
fn the_regions_are_the_parts_of_the_world_with_zones_and_then_utc() {
    let fake = Fake::new();
    assert_eq!(
        fake.zone().regions(),
        ["Africa", "America", "Asia", "UTC"],
        "an empty or old-name folder is not a region"
    );
}

#[test]
fn a_region_lists_its_zones_and_nothing_that_is_not_one() {
    let fake = Fake::new();
    assert_eq!(
        fake.zone().zones("America"),
        [
            "America/Argentina/Buenos_Aires",
            "America/Chicago",
            "America/Indiana/Indianapolis",
            "America/New_York",
        ]
    );
    assert_eq!(fake.zone().zones("Asia"), ["Asia/Tokyo"]);
    assert!(
        fake.zone().zones("US").is_empty(),
        "old names are not a region"
    );
    assert!(fake.zone().zones("posix").is_empty());
    assert!(fake.zone().zones("../zoneinfo").is_empty());
}

#[test]
fn the_zone_in_force_is_what_timedatectl_says() {
    let fake = Fake::new();
    assert_eq!(fake.zone().current().as_deref(), Some("Etc/UTC"));
    fake.zone().set("Asia/Tokyo").unwrap();
    assert_eq!(fake.stored(), "Asia/Tokyo");
    assert_eq!(fake.zone().current().as_deref(), Some("Asia/Tokyo"));
}

#[test]
fn only_a_zone_in_the_folder_is_set() {
    let fake = Fake::new();
    for bad in [
        "Nowhere/Land",
        "",
        "../timedatectl",
        "/etc/passwd",
        "America",
        "America/README",
        "tzdata.zi",
        "America//New_York",
    ] {
        assert!(fake.zone().set(bad).is_err(), "{bad:?} was set");
    }
    assert_eq!(fake.stored(), "Etc/UTC", "a refused zone was written");
}

#[test]
fn a_timedatectl_that_fails_says_why() {
    let fake = Fake::new();
    zone_file(&fake.dir.path().join("zoneinfo"), "Broken/Zone");
    assert_eq!(
        fake.zone().set("Broken/Zone").unwrap_err(),
        "no write access"
    );
}

#[test]
fn zones_read_as_places() {
    assert_eq!(timezone::label("America/New_York"), "New York");
    assert_eq!(
        timezone::label("America/Argentina/Buenos_Aires"),
        "Argentina / Buenos Aires"
    );
    assert_eq!(timezone::label("Etc/UTC"), "UTC");
    assert_eq!(timezone::label("UTC"), "UTC");
}

#[test]
fn there_is_no_time_zone_without_a_timedatectl() {
    let missing: PathBuf = tempfile::tempdir().unwrap().path().join("timedatectl");
    std::env::set_var(timezone::TIMEDATECTL_ENV, &missing);
    assert!(TimeZone::detect().is_none(), "found one that is not there");
    let fake = Fake::new();
    std::env::set_var(
        timezone::TIMEDATECTL_ENV,
        fake.dir.path().join("timedatectl"),
    );
    std::env::set_var(timezone::ZONEINFO_ENV, fake.dir.path().join("zoneinfo"));
    let found = TimeZone::detect().expect("the one named");
    assert_eq!(found.regions().len(), 4);
    std::env::remove_var(timezone::TIMEDATECTL_ENV);
    std::env::remove_var(timezone::ZONEINFO_ENV);
    assert!(
        TimeZone::detect().is_none(),
        "not on BaseOS, and no one asked"
    );
}

fn on_general(a: &mut App) {
    a.apply(Action::QuickMenu);
    press(a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::GENERAL[0]));
}

fn down_to(a: &mut App, row: QuickRow) {
    for _ in 0..QuickRow::GENERAL.len() {
        if a.quick_menu() == Some(row) {
            return;
        }
        press(a, Btn::Down);
    }
    panic!("no {row:?} row");
}

#[test]
fn the_row_is_not_there_where_there_is_no_timedatectl() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let a = booted(&d);
    assert!(a.hidden_rows().contains(&QuickRow::TimeZone));
    let mut a = booted(&d);
    a.set_time_zone(Some(Fake::new().zone()));
    assert!(!a.hidden_rows().contains(&QuickRow::TimeZone));
}

#[test]
fn a_zone_is_picked_by_region_and_then_by_city() {
    let fake = Fake::new();
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = booted(&d);
    a.set_time_zone(Some(fake.zone()));
    on_general(&mut a);
    down_to(&mut a, QuickRow::TimeZone);
    press(&mut a, Btn::A);

    let page = list(&a);
    assert_eq!(page.title, "Time Zone");
    assert_eq!(page.status, "Now UTC");
    assert_eq!(labels(&a), ["Africa", "America", "Asia", "UTC"]);
    assert_eq!(page.cursor, 3, "the cursor starts on the region it is in");
    assert_eq!(page.rows[3].detail, "Now");

    // Up to America and in.
    press(&mut a, Btn::Up);
    press(&mut a, Btn::Up);
    press(&mut a, Btn::A);
    assert_eq!(list(&a).title, "America");
    assert_eq!(
        labels(&a),
        [
            "Argentina / Buenos Aires",
            "Chicago",
            "Indiana / Indianapolis",
            "New York"
        ]
    );

    // B goes back to the regions, on the one it came from.
    press(&mut a, Btn::B);
    assert_eq!(list(&a).title, "Time Zone");
    assert_eq!(list(&a).cursor, 1);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    assert_eq!(fake.stored(), "America/New_York");
    assert!(a.page_model().is_none(), "the picker is left open");
    assert_eq!(a.quick_menu(), Some(QuickRow::TimeZone));

    // Open again: it is on the zone now in force.
    press(&mut a, Btn::A);
    assert_eq!(list(&a).status, "Now New York");
    press(&mut a, Btn::A);
    let page = list(&a);
    assert_eq!(page.cursor, 3);
    assert_eq!(page.rows[3].detail, "Now");
}

#[test]
fn a_zone_that_will_not_set_stays_on_the_page_with_the_reason() {
    let fake = Fake::new();
    zone_file(&fake.dir.path().join("zoneinfo"), "Africa/Broken");
    std::fs::write(
        fake.dir.path().join("timedatectl"),
        "#!/bin/sh\ncase \"$1\" in show) echo Etc/UTC ;; *) echo 'read-only' >&2; exit 1 ;; esac\n",
    )
    .unwrap();
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = booted(&d);
    a.set_time_zone(Some(fake.zone()));
    on_general(&mut a);
    down_to(&mut a, QuickRow::TimeZone);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    for _ in 0..4 {
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::Up);
    press(&mut a, Btn::Up);
    press(&mut a, Btn::Up);
    press(&mut a, Btn::A);
    press(&mut a, Btn::A);
    assert_eq!(list(&a).status, "read-only");
    press(&mut a, Btn::B);
    press(&mut a, Btn::B);
    assert!(a.page_model().is_none());
}
