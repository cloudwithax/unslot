mod common;

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use common::{app_booting_at, app_booting_with_clock, tmp_root_with_carts, Clock};
use slot::app::{App, Phase};
use slot::clock::{self, Keep, Mark, NetTime};
use slot::wifi::WifiView;
use slot_input::{Action, Btn};
use slot_power::{Power, SimPlatform};
use slot_store::{read_slot_state, write_slot_state, SlotState};
use slot_ui::{ClockPicker, Field, QuickRow};
use tempfile::TempDir;

#[test]
fn the_clock_is_asked_for_once_and_only_once() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let a = App::boot(d.path());
    assert!(
        matches!(a.phase(), Phase::SetClock { .. }),
        "not asked on first launch"
    );

    let mut a = App::boot(d.path());
    a.confirm_clock();
    assert!(read_slot_state(d.path()).clock_set);
    let again = App::boot(d.path());
    assert!(
        !matches!(again.phase(), Phase::SetClock { .. }),
        "asked twice"
    );
}

#[test]
fn the_clock_comes_before_a_seated_cart() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Emerald".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let a = App::boot(d.path());
    assert!(matches!(a.phase(), Phase::SetClock { .. }));
}

#[test]
fn confirming_writes_the_picked_time_to_the_platform() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, clock) = app_booting_with_clock(d.path());
    a.apply(Action::GbaDown(Btn::Up));
    a.confirm_clock();
    assert_ne!(clock.get(), 0, "the platform clock was never set");
}

#[test]
fn the_picker_starts_from_the_clock_the_platform_already_has() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, clock) = app_booting_at(d.path(), 1_700_000_000);
    a.confirm_clock();
    assert_eq!(
        clock.get(),
        1_700_000_000,
        "confirming the clock as it stands moved it"
    );
}

#[test]
fn a_field_wraps_rather_than_running_off_the_end() {
    let mut c = ClockPicker::from_secs(0);
    c.field(Field::Month);
    for _ in 0..13 {
        c.up();
    }
    assert!(
        (1..=12).contains(&c.month()),
        "month {} left the calendar",
        c.month()
    );
}

#[test]
fn february_29_is_reachable_in_a_leap_year_and_not_otherwise() {
    let mut c = ClockPicker::from_ymd(2028, 2, 28);
    c.field(Field::Day);
    c.up();
    assert_eq!(c.day(), 29, "2028 is a leap year");
    let mut c = ClockPicker::from_ymd(2027, 2, 28);
    c.field(Field::Day);
    c.up();
    assert_eq!(c.day(), 1, "2027 has no 29th of February");
}

#[test]
fn a_day_the_new_month_does_not_have_is_pulled_back() {
    let mut c = ClockPicker::from_ymd(2026, 1, 31);
    c.field(Field::Month);
    c.up();
    assert_eq!((c.month(), c.day()), (2, 28));
}

#[test]
fn the_picker_hands_back_utc_rather_than_what_was_typed() {
    let mut c = ClockPicker::from_ymd(2026, 8, 12);
    c.field(Field::Hour);
    for _ in 0..9 {
        c.up();
    }
    let typed = c.secs();
    c.field(Field::Offset);
    for _ in 0..10 {
        c.down();
    }
    assert_eq!(c.offset_min(), -300);
    assert_eq!(
        c.secs(),
        typed + 300 * 60,
        "09:00 local at UTC-5 is 14:00 UTC"
    );
}

#[test]
fn the_offset_steps_in_half_hours_because_real_zones_do() {
    let mut c = ClockPicker::from_ymd(2026, 8, 12);
    c.field(Field::Offset);
    c.up();
    assert_eq!(c.offset_min(), 30);
    c.up();
    assert_eq!(c.offset_min(), 60);
}

#[test]
fn the_offset_stops_at_the_ends_of_the_real_range() {
    let mut c = ClockPicker::from_ymd(2026, 8, 12);
    c.field(Field::Offset);
    for _ in 0..40 {
        c.up();
    }
    assert_eq!(c.offset_min(), 840, "walked past UTC+14");
    for _ in 0..80 {
        c.down();
    }
    assert_eq!(c.offset_min(), -720, "walked past UTC-12");
}

#[test]
fn the_offset_is_part_of_the_line_of_type() {
    let mut c = ClockPicker::from_ymd(2026, 8, 12);
    let before = c.text();
    c.field(Field::Offset);
    c.down();
    assert_ne!(c.text(), before);
    assert!(c.text().contains("-00:30"), "{}", c.text());
}

#[test]
fn confirming_persists_the_offset_and_sets_the_platform_to_utc() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut a, clock) = app_booting_at(d.path(), 1_700_000_000);
    for _ in 0..8 {
        a.apply(Action::GbaDown(Btn::Right));
    }
    for _ in 0..4 {
        a.apply(Action::GbaDown(Btn::Down));
    }
    a.confirm_clock();
    assert_eq!(read_slot_state(d.path()).utc_offset_min, -120);
    assert_eq!(
        clock.get(),
        1_700_000_000 + 120 * 60,
        "the platform was set to local rather than to utc"
    );
}

#[test]
fn the_wall_clock_is_local_rather_than_the_utc_the_card_keeps() {
    let d = tmp_root_with_carts(&["Emerald"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            utc_offset_min: -300,
            ..SlotState::default()
        },
    )
    .unwrap();
    let (a, _clock) = app_booting_at(d.path(), 1_700_000_000);
    assert_eq!(a.wall_secs(), 1_700_000_000 - 300 * 60);
}

#[test]
fn a_clock_that_never_got_set_is_asked_for_again() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    let (a, _clock) = app_booting_at(d.path(), 0);
    assert!(
        matches!(a.phase(), Phase::SetClock { .. }),
        "a 1970 clock was taken at face value: {:?}",
        a.phase()
    );
}

#[test]
fn a_clock_that_looks_like_a_real_date_is_not_asked_for_again() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    let (a, _clock) = app_booting_at(d.path(), 1_786_568_000);
    assert!(
        !matches!(a.phase(), Phase::SetClock { .. }),
        "asked again for a clock that was already right"
    );
}

const AT: i64 = 1_786_568_022;
const OPEN_FOR: i64 = 100;

#[derive(Copy, Clone, Debug)]
enum Way {
    FirstBoot,
    QuickMenu,
}

fn clock_screen(way: Way) -> (TempDir, App, Clock) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    if let Way::QuickMenu = way {
        write_slot_state(
            d.path(),
            &SlotState {
                clock_set: true,
                utc_offset_min: -300,
                ..SlotState::default()
            },
        )
        .unwrap();
    }
    let (mut a, clock) = app_booting_at(d.path(), AT);
    if let Way::QuickMenu = way {
        a.apply(Action::QuickMenu);
        for _ in 0..QuickRow::General.position(&[]) {
            a.apply(Action::GbaDown(Btn::Down));
        }
        a.apply(Action::GbaDown(Btn::A));
        for _ in 0..QuickRow::DateTime.position(&a.hidden_rows()) {
            a.apply(Action::GbaDown(Btn::Down));
        }
        a.apply(Action::GbaDown(Btn::A));
    }
    assert!(
        matches!(a.phase(), Phase::SetClock { .. }),
        "{way:?} never reached the clock: {:?}",
        a.phase()
    );
    (d, a, clock)
}

#[test]
fn confirming_the_clock_untouched_leaves_it_where_it_is() {
    for way in [Way::FirstBoot, Way::QuickMenu] {
        let (_d, mut a, clock) = clock_screen(way);
        clock.advance(OPEN_FOR);
        a.apply(Action::GbaDown(Btn::A));
        assert_eq!(
            clock.get(),
            AT + OPEN_FOR,
            "{way:?}: an untouched confirm moved the clock by {} s",
            clock.get() - (AT + OPEN_FOR)
        );
    }
}

#[test]
fn changing_the_minute_moves_the_clock_by_exactly_that_minute() {
    for way in [Way::FirstBoot, Way::QuickMenu] {
        let (_d, mut a, clock) = clock_screen(way);
        for _ in 0..4 {
            a.apply(Action::GbaDown(Btn::Right));
        }
        assert_eq!(a.picker().expect("on the clock").cursor(), Field::Minute);
        a.apply(Action::GbaDown(Btn::Up));
        clock.advance(OPEN_FOR);
        a.apply(Action::GbaDown(Btn::A));
        assert_eq!(
            clock.get(),
            AT + OPEN_FOR + 60,
            "{way:?}: a minute on moved the clock by {} s",
            clock.get() - (AT + OPEN_FOR)
        );
    }
}

#[test]
fn changing_only_the_offset_moves_utc_by_exactly_that_change() {
    for way in [Way::FirstBoot, Way::QuickMenu] {
        let (d, mut a, clock) = clock_screen(way);
        let before = a.picker().expect("on the clock").offset_min();
        for _ in 0..5 {
            a.apply(Action::GbaDown(Btn::Right));
        }
        a.apply(Action::GbaDown(Btn::Down));
        clock.advance(OPEN_FOR);
        a.apply(Action::GbaDown(Btn::A));
        assert_eq!(
            clock.get(),
            AT + OPEN_FOR + 30 * 60,
            "{way:?}: half an hour west moved the clock by {} s",
            clock.get() - (AT + OPEN_FOR)
        );
        assert_eq!(
            i64::from(read_slot_state(d.path()).utc_offset_min),
            before - 30,
            "{way:?}: the offset was not saved"
        );
    }
}

/// The last time the card was sure of, as `CLOCK_IS_SET` names it elsewhere.
const KNOWN: i64 = 1_786_568_000;
/// A firmware's build date: above the floor, so the old check waved it through as a real time.
const BUILD_DATE: i64 = 1_700_000_000;
const DAY: i64 = 86_400;

fn the_card_knows(root: &std::path::Path) {
    clock::write(
        root,
        Mark {
            utc: KNOWN,
            uncertain: false,
        },
    )
    .expect("write clock");
}

#[test]
fn a_flat_battery_puts_the_clock_back_to_the_last_time_the_card_knew() {
    let d = tmp_root_with_carts(&["Emerald"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    the_card_knows(d.path());
    let (a, clock) = app_booting_at(d.path(), 0);
    assert_eq!(clock.get(), KNOWN, "the clock was left at 1970");
    assert!(
        !matches!(a.phase(), Phase::SetClock { .. }),
        "asked for a clock the card already knew"
    );
    assert!(
        clock::read(d.path())
            .expect("the clock is still written")
            .uncertain,
        "the put-back time was not marked as behind"
    );
}

#[test]
fn a_build_date_behind_the_last_known_time_is_put_back() {
    let d = tmp_root_with_carts(&["Emerald"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    the_card_knows(d.path());
    let (a, clock) = app_booting_at(d.path(), BUILD_DATE);
    assert_eq!(
        clock.get(),
        KNOWN,
        "a firmware's build date was taken for the time"
    );
    assert!(!matches!(a.phase(), Phase::SetClock { .. }));
}

#[test]
fn a_clock_that_kept_its_time_is_left_alone() {
    let d = tmp_root_with_carts(&["Emerald"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    the_card_knows(d.path());
    let (_a, clock) = app_booting_at(d.path(), KNOWN + 3_600);
    assert_eq!(
        clock.get(),
        KNOWN + 3_600,
        "a clock that ran on was put back"
    );
}

#[test]
fn a_card_with_no_memory_of_the_time_still_asks_for_it() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    let (a, clock) = app_booting_at(d.path(), 0);
    assert!(
        matches!(a.phase(), Phase::SetClock { .. }),
        "the picker was skipped with nothing to put back: {:?}",
        a.phase()
    );
    assert_eq!(clock.get(), 0, "a clock was invented from nothing");
    assert_eq!(
        clock::read(d.path()),
        None,
        "a clock that never got set was written down"
    );
}

#[test]
fn a_put_back_clock_is_corrected_once_the_wifi_is_up() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            wifi: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    the_card_knows(d.path());
    let (mut a, clock) = app_booting_at(d.path(), 0);
    assert_eq!(clock.get(), KNOWN, "the clock was not put back");
    let asked = Arc::new(AtomicUsize::new(0));
    a.set_net_time(Box::new(Answered {
        secs: Some(KNOWN + DAY),
        asked: asked.clone(),
    }));
    join_the_open_network(&mut a);
    within(&mut a, |_| clock.get() == KNOWN + DAY);
    assert_eq!(
        clock::read(d.path()).expect("the clock is still written"),
        Mark {
            utc: KNOWN + DAY,
            uncertain: false
        },
        "the correction was not written down"
    );
}

/// The network's answer, handed straight back, counting how often it was asked.
struct Answered {
    secs: Option<i64>,
    asked: Arc<AtomicUsize>,
}

impl NetTime for Answered {
    fn ask(&mut self) -> Receiver<Option<i64>> {
        self.asked.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = channel();
        let _ = tx.send(self.secs);
        rx
    }
}

/// Ticks the app until `done` holds, so a thread it started has had its say.
fn within(a: &mut App, done: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut now = 0;
    while !done(a) && Instant::now() < deadline {
        now += 16;
        a.tick_ms(now);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(done(a), "it never settled: {:?}", a.phase());
}

/// Turns the radio on and joins the open network in range, as the pages do.
fn join_the_open_network(a: &mut App) {
    let press = |a: &mut App, btn: Btn| {
        a.apply(Action::GbaDown(btn));
        a.apply(Action::GbaUp(btn));
    };
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::MAIN.len() {
        if a.quick_menu() == Some(QuickRow::Network) {
            break;
        }
        press(a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::Network), "no Network row");
    press(a, Btn::A);
    for _ in 0..QuickRow::NETWORK.len() {
        if a.quick_menu() == Some(QuickRow::WifiNetworks) {
            break;
        }
        press(a, Btn::Down);
    }
    press(a, Btn::A);
    assert!(
        matches!(a.phase(), Phase::Networks { .. }),
        "the network list did not open: {:?}",
        a.phase()
    );
    within(a, |a| !a.wifi_view().networks.is_empty());
    press(a, Btn::Down); // "Cafe Guest", the open one, comes after "Home-5G"
    press(a, Btn::A);
    within(a, |a| a.wifi_view().connected.is_some());
}

fn keep_at(root: &std::path::Path, secs: i64, mark: Option<Mark>) -> (Keep, Power) {
    if let Some(mark) = mark {
        clock::write(root, mark).expect("write clock");
    }
    let mut keep = Keep::load(root);
    keep.set_net_time(Box::new(Answered {
        secs: None,
        asked: Arc::default(),
    }));
    let platform = SimPlatform::at(root.to_path_buf()).stopped_at(secs);
    (
        keep,
        Power::new(Box::new(platform), Duration::from_secs(60)),
    )
}

fn sure_mark() -> Option<Mark> {
    Some(Mark {
        utc: KNOWN,
        uncertain: false,
    })
}

#[test]
fn the_time_is_written_down_while_slot_runs() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut keep, mut power) = keep_at(d.path(), KNOWN, None);
    keep.tick(d.path(), &mut power, 0, false);
    assert_eq!(
        clock::read(d.path()),
        Some(Mark {
            utc: KNOWN,
            uncertain: false
        }),
        "the first tick of a run wrote nothing"
    );
    power.set_clock(KNOWN + 120);
    keep.tick(d.path(), &mut power, 60_000, false);
    assert_eq!(
        clock::read(d.path()).unwrap().utc,
        KNOWN,
        "written again a minute later"
    );
    keep.tick(d.path(), &mut power, 10 * 60_000, false);
    assert_eq!(
        clock::read(d.path()).unwrap().utc,
        KNOWN + 120,
        "ten minutes went unwritten"
    );
    power.set_clock(KNOWN + 180);
    keep.save(d.path(), KNOWN + 180, 600_000);
    assert_eq!(
        clock::read(d.path()).unwrap().utc,
        KNOWN + 180,
        "the write before slot stops was missed"
    );
}

#[test]
fn a_clock_that_never_got_set_is_never_written_down() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut keep, mut power) = keep_at(d.path(), 0, None);
    keep.tick(d.path(), &mut power, 0, false);
    assert_eq!(
        clock::read(d.path()),
        None,
        "a 1970 clock was written down as the time"
    );
}

#[test]
fn a_clock_behind_what_the_card_knows_is_not_written_down() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut keep, mut power) = keep_at(d.path(), BUILD_DATE, sure_mark());
    keep.tick(d.path(), &mut power, 0, false);
    assert_eq!(
        clock::read(d.path()),
        sure_mark(),
        "a build date took the place of the time the card knew"
    );
}

#[test]
fn a_put_back_clock_is_corrected_once_from_the_network() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut keep, mut power) = keep_at(d.path(), 0, sure_mark());
    let asked = Arc::new(AtomicUsize::new(0));
    keep.set_net_time(Box::new(Answered {
        secs: Some(KNOWN + DAY),
        asked: asked.clone(),
    }));
    assert_eq!(keep.restore(d.path(), &mut power), Some(KNOWN));
    assert_eq!(power.now(), KNOWN);
    assert!(keep.uncertain(), "a put-back time was not marked as behind");

    keep.tick(d.path(), &mut power, 0, false);
    assert_eq!(power.now(), KNOWN, "corrected with no Wi-Fi");
    assert_eq!(asked.load(Ordering::Relaxed), 0, "asked with no Wi-Fi");

    keep.tick(d.path(), &mut power, 16, true);
    keep.tick(d.path(), &mut power, 32, true);
    assert_eq!(power.now(), KNOWN + DAY, "the network's time was not taken");
    assert_eq!(
        clock::read(d.path()).expect("the clock is still written"),
        Mark {
            utc: KNOWN + DAY,
            uncertain: false
        }
    );
    assert_eq!(asked.load(Ordering::Relaxed), 1, "asked more than once");
}

#[test]
fn a_network_that_says_nothing_is_left_alone_for_a_while() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut keep, mut power) = keep_at(d.path(), 0, sure_mark());
    let asked = Arc::new(AtomicUsize::new(0));
    keep.set_net_time(Box::new(Answered {
        secs: None,
        asked: asked.clone(),
    }));
    keep.restore(d.path(), &mut power);
    keep.tick(d.path(), &mut power, 0, true);
    keep.tick(d.path(), &mut power, 16, true);
    assert_eq!(asked.load(Ordering::Relaxed), 1, "asked twice at once");
    keep.tick(d.path(), &mut power, 60_000, true);
    assert_eq!(
        asked.load(Ordering::Relaxed),
        1,
        "asked again a minute later"
    );
    keep.tick(d.path(), &mut power, 5 * 60_000 + 100, true);
    assert_eq!(asked.load(Ordering::Relaxed), 2, "never asked again");
    assert_eq!(power.now(), KNOWN, "a clock was invented from nothing");
}

#[test]
fn the_network_is_left_alone_while_the_clock_is_sure() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut keep, mut power) = keep_at(d.path(), KNOWN, sure_mark());
    let asked = Arc::new(AtomicUsize::new(0));
    keep.set_net_time(Box::new(Answered {
        secs: Some(KNOWN + DAY),
        asked: asked.clone(),
    }));
    keep.tick(d.path(), &mut power, 0, true);
    assert_eq!(
        asked.load(Ordering::Relaxed),
        0,
        "asked over a clock it trusts"
    );
    assert_eq!(power.now(), KNOWN);
}

#[test]
fn the_network_never_moves_a_clock_the_player_set() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let (mut keep, mut power) = keep_at(d.path(), 0, sure_mark());
    keep.set_net_time(Box::new(Answered {
        secs: Some(KNOWN + DAY),
        asked: Arc::default(),
    }));
    keep.restore(d.path(), &mut power);
    power.set_clock(KNOWN + 60);
    keep.sure(d.path(), KNOWN + 60);
    assert!(!keep.uncertain());
    keep.tick(d.path(), &mut power, 0, true);
    keep.tick(d.path(), &mut power, 16, true);
    assert_eq!(power.now(), KNOWN + 60, "the network overrode the player");
}

#[test]
fn the_time_is_read_from_the_replys_date_header() {
    let reply = "HTTP/2 200 \r\nserver: GitHub.com\r\nDate: Wed, 12 Aug 2026 18:23:42 GMT\r\n\r\n";
    assert_eq!(clock::date_from_headers(reply), Some(1_786_559_022));
    let lower = "HTTP/1.1 204 No Content\r\ndate: Wed, 12 Aug 2026 18:23:42 GMT\r\n\r\n";
    assert_eq!(clock::date_from_headers(lower), Some(1_786_559_022));
}

#[test]
fn a_reply_with_no_date_to_trust_gives_no_time() {
    assert_eq!(
        clock::date_from_headers("HTTP/2 200 \r\nserver: GitHub.com\r\n\r\n"),
        None
    );
    assert_eq!(clock::date_from_headers("Date: not a date\r\n"), None);
    assert_eq!(
        clock::date_from_headers("Date: Wed, 12 Foo 2026 18:23:42 GMT\r\n"),
        None
    );
    // Out-of-range years (e.g. captive portal or malformed Date headers) must be rejected.
    assert_eq!(
        clock::date_from_headers("Date: Fri, 31 Dec 1999 23:59:59 GMT\r\n"),
        None
    );
    assert_eq!(
        clock::date_from_headers("Date: Tue, 31 Dec 2019 23:59:59 GMT\r\n"),
        None
    );
    assert_eq!(
        clock::date_from_headers("Date: Sat, 01 Jan 2101 00:00:00 GMT\r\n"),
        None
    );
    assert_eq!(
        clock::date_from_headers("Date: Wed, 12 Aug 999999999999 18:23:42 GMT\r\n"),
        None
    );
    assert_eq!(
        clock::date_from_headers("Date: Wed, 01 Jan 2020 00:00:00 GMT\r\n"),
        Some(clock::CLOCK_FLOOR)
    );
    assert!(
        clock::date_from_headers("Date: Fri, 31 Dec 2100 23:59:59 GMT\r\n").is_some(),
        "upper bound 2100 should still be accepted"
    );
}

#[test]
fn clock_sync_waits_for_an_ip_address_rather_than_racing_dhcp() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            wifi: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    the_card_knows(d.path());
    let (mut a, clock) = app_booting_at(d.path(), 0);
    assert_eq!(clock.get(), KNOWN);
    let asked = Arc::new(AtomicUsize::new(0));
    a.set_net_time(Box::new(Answered {
        secs: Some(KNOWN + DAY),
        asked: asked.clone(),
    }));

    // Associated with the AP, but udhcpc has not handed out an IP yet: must not fetch.
    a.set_wifi_view(WifiView {
        on: true,
        connected: Some("Cafe Guest".into()),
        ip: None,
        ..WifiView::default()
    });
    a.tick_ms(16);
    a.tick_ms(500);
    assert_eq!(
        asked.load(Ordering::Relaxed),
        0,
        "asked the network before DHCP assigned an IP"
    );
    assert_eq!(clock.get(), KNOWN);

    // Once DHCP assigns an IP, the first sync fires immediately without backoff.
    a.set_wifi_view(WifiView {
        on: true,
        connected: Some("Cafe Guest".into()),
        ip: Some("192.168.1.42".into()),
        ..WifiView::default()
    });
    a.tick_ms(516);
    a.tick_ms(532);
    assert_eq!(asked.load(Ordering::Relaxed), 1);
    assert_eq!(clock.get(), KNOWN + DAY);
    assert_eq!(
        clock::read(d.path()),
        Some(Mark {
            utc: KNOWN + DAY,
            uncertain: false,
        })
    );
}

#[test]
fn a_card_that_knows_the_time_does_not_ask_though_the_picker_never_confirmed_it() {
    let d = tmp_root_with_carts(&["Emerald"]);
    the_card_knows(d.path());
    let (a, clock) = app_booting_at(d.path(), KNOWN + 60);
    assert!(
        !matches!(a.phase(), Phase::SetClock { .. }),
        "asked for a clock the card already knew: {:?}",
        a.phase()
    );
    assert_eq!(clock.get(), KNOWN + 60);
}

#[test]
fn a_clock_a_minute_behind_the_card_is_left_alone() {
    let d = tmp_root_with_carts(&["Emerald"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    the_card_knows(d.path());
    let (_a, clock) = app_booting_at(d.path(), KNOWN - 60);
    assert_eq!(
        clock.get(),
        KNOWN - 60,
        "a clock within a restart of the card's time was put back"
    );
}
