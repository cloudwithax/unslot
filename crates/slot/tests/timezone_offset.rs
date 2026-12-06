//! The clock in a time zone. Its own file because it sets the process's TZ, which the C library
//! reads, and no other test should be reading the time while it is set.

mod common;

use common::{app_booting_at, tmp_root_with_carts};
use slot::timezone::{self, TimeZone};

#[test]
fn the_clock_is_the_zones_and_moves_with_its_summer_time() {
    // Five and a half hours ahead for the winter and an hour more for the summer, as POSIX
    // writes it: a zone with no zoneinfo file behind it.
    std::env::set_var("TZ", "XXX-5:30YYY-6:30,M3.5.0/0,M10.5.0/0");
    let zone = TimeZone::new("/nonexistent/timedatectl", "/nonexistent/zoneinfo");
    zone.enable();
    let january = 1_767_225_600;
    let july = 1_783_900_800;
    assert_eq!(zone.offset_secs(january), 5 * 3600 + 1800);
    assert_eq!(zone.offset_secs(july), 6 * 3600 + 1800);
    assert_eq!(timezone::local(january), january + 19_800);

    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let (mut a, _clock) = app_booting_at(d.path(), january);
    assert_eq!(
        a.wall_secs(),
        january,
        "no zone yet: the offset the player set"
    );
    a.set_time_zone(Some(zone));
    assert_eq!(a.wall_secs() - january, 19_800);
}
