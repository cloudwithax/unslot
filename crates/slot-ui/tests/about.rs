use slot_gfx::Canvas;
use slot_power::{Battery, Charge};
use slot_ui::{
    about_face, about_rect, about_rows, size_label, sticker_rect, AboutInfo, Storage, ABOUT_H,
    ABOUT_W, MOUTH_H,
};

const GB: u64 = 1 << 30;

fn info() -> AboutInfo {
    AboutInfo {
        version: "v1.4.0".into(),
        device: "Anbernic RG34XX SP \u{b7} H700".into(),
        os: "BaseOS 1.3.0 \u{b7} Linux 4.9.170".into(),
        hostname: "unslot".into(),
        ip: Some("192.168.1.42".into()),
        battery: Some(Battery {
            percent: 87,
            charge: Charge::Charging,
        }),
        storage: Some(Storage {
            used: 10 * GB,
            total: 40 * GB,
        }),
    }
}

#[test]
fn sizes_read_in_the_units_the_sync_line_uses() {
    assert_eq!(size_label(0), "0 MB");
    assert_eq!(size_label(1), "1 MB");
    assert_eq!(size_label(300 << 20), "300 MB");
    assert_eq!(size_label(GB), "1.0 GB");
    assert_eq!(size_label(GB * 123 / 10), "12.3 GB");
    assert_eq!(size_label(GB * 1536), "1.5 TB");
}

#[test]
fn the_storage_line_reads_used_of_total() {
    let s = Storage {
        used: GB * 123 / 10,
        total: GB * 594 / 10,
    };
    assert_eq!(s.label(), "12.3 GB of 59.4 GB used");
}

#[test]
fn the_meter_fills_by_the_share_used_and_never_past_full() {
    let at = |used, total| Storage { used, total }.fraction();
    assert_eq!(at(10 * GB, 40 * GB), 0.25);
    assert_eq!(at(0, 40 * GB), 0.0);
    assert_eq!(at(40 * GB, 40 * GB), 1.0);
    assert_eq!(at(50 * GB, 40 * GB), 1.0);
    // A card statvfs could not size is empty, not a division by nothing.
    assert_eq!(at(0, 0), 0.0);
}

#[test]
fn every_support_detail_has_a_row() {
    let rows = about_rows(&info());
    let read = |label: &str| {
        rows.iter()
            .find(|(l, _)| *l == label)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| panic!("no {label} row in {rows:?}"))
    };
    assert_eq!(read("VERSION"), "v1.4.0");
    assert_eq!(read("DEVICE"), "Anbernic RG34XX SP \u{b7} H700");
    assert_eq!(read("OS"), "BaseOS 1.3.0 \u{b7} Linux 4.9.170");
    assert_eq!(read("HOSTNAME"), "unslot");
    assert_eq!(read("IP"), "192.168.1.42");
    assert_eq!(read("BATTERY"), "87% \u{b7} charging");
    assert_eq!(read("STORAGE"), "10.0 GB of 40.0 GB used");
}

#[test]
fn what_cannot_be_read_says_so_rather_than_going_blank() {
    let rows = about_rows(&AboutInfo {
        ip: None,
        battery: None,
        storage: None,
        ..info()
    });
    let values: Vec<&str> = rows.iter().map(|(_, v)| v.as_str()).collect();
    assert!(values.contains(&"Not connected"), "{values:?}");
    assert!(values.iter().all(|v| !v.is_empty()), "{values:?}");
}

#[test]
fn a_full_battery_and_a_draining_one_read_differently() {
    let battery = |charge| {
        let rows = about_rows(&AboutInfo {
            battery: Some(Battery {
                percent: 100,
                charge,
            }),
            ..info()
        });
        rows.into_iter().find(|(l, _)| *l == "BATTERY").unwrap().1
    };
    assert_eq!(battery(Charge::Full), "100% \u{b7} full");
    assert_eq!(battery(Charge::Discharging), "100%");
}

/// How many pixels along the meter's middle are filled in the panel's ink.
fn filled_along_meter(storage: Storage) -> usize {
    let face = about_face(&AboutInfo {
        storage: Some(storage),
        ..info()
    });
    assert_eq!((face.w, face.h), (ABOUT_W, ABOUT_H));
    // The meter sits on the bottom line; its middle is 8 + 15 above the panel's foot. Only the
    // left half of the line, where the size text never reaches.
    let y = (ABOUT_H - 8 - 15) as usize;
    (0..ABOUT_W as usize / 2)
        .filter(|x| {
            let at = (y * ABOUT_W as usize + x) * 4;
            face.rgba[at..at + 3] == [0xf6, 0xf4, 0xef]
        })
        .count()
}

#[test]
fn the_meter_draws_more_ink_as_the_card_fills() {
    let quarter = filled_along_meter(Storage {
        used: 10 * GB,
        total: 40 * GB,
    });
    let most = filled_along_meter(Storage {
        used: 30 * GB,
        total: 40 * GB,
    });
    assert!(quarter > 20, "a quarter-full card drew {quarter} pixels");
    assert!(
        most > quarter + 80,
        "{quarter} filled at 25%, {most} at 75%"
    );
}

#[test]
fn the_panel_is_a_rounded_opaque_plate() {
    let face = about_face(&info());
    let alpha = |x: u32, y: u32| face.rgba[((y * ABOUT_W + x) * 4 + 3) as usize];
    assert_eq!(alpha(0, 0), 0, "the corner is not rounded off");
    assert_eq!(alpha(ABOUT_W - 1, ABOUT_H - 1), 0);
    assert_eq!(alpha(ABOUT_W / 2, ABOUT_H / 2), 255);
}

#[test]
fn the_sticker_and_panel_stack_above_the_slot_on_every_canvas() {
    for canvas in [
        Canvas { w: 720.0, h: 480.0 },
        Canvas { w: 720.0, h: 720.0 },
        Canvas { w: 720.0, h: 540.0 },
        Canvas { w: 640.0, h: 480.0 },
    ] {
        let (sx, sy, sw, sh) = sticker_rect(canvas);
        let (px, py, pw, ph) = about_rect(canvas);
        assert!(sy >= 0.0, "{canvas:?}: the sticker starts at {sy}");
        assert!(
            py >= sy + sh,
            "{canvas:?}: the panel at {py} overlaps the sticker"
        );
        assert!(
            py + ph <= canvas.h - MOUTH_H,
            "{canvas:?}: the panel runs into the slot, to {}",
            py + ph
        );
        assert_eq!((sx, sw), (px, pw), "{canvas:?}: the two are not one column");
        assert!(sx >= 16.0 && sx + sw <= canvas.w - 16.0, "{canvas:?}");
    }
}
