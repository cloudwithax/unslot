use slot_store::{parse_stamp, Platform, FF_SPEEDS};
use slot_ui::{
    date_time_text, quick_caret_face, quick_label_face, value_face, ClockPicker, QuickRow,
    QuickValue, UndoFace, MENU_PAD,
};

fn inked(f: &UndoFace, x: u32, y: u32) -> bool {
    f.rgba[((y * f.w + x) * 4 + 3) as usize] > 128
}

fn ink_columns(f: &UndoFace) -> (u32, u32) {
    let cols: Vec<u32> = (0..f.w)
        .filter(|&x| (0..f.h).any(|y| inked(f, x, y)))
        .collect();
    (
        *cols.first().expect("an empty face"),
        *cols.last().expect("an empty face"),
    )
}

#[test]
fn the_type_sits_exactly_menu_pad_in_from_both_sides_of_its_face() {
    for f in [
        quick_label_face(QuickRow::FastForwardSound, true),
        quick_label_face(QuickRow::Rumble, true),
        value_face("Off", false),
        value_face(QuickValue::Speed6.text(), true),
        value_face("SEP 15 16:35", true),
    ] {
        let (first, last) = ink_columns(&f);
        let right = f.w - 1 - MENU_PAD;
        assert!(
            (MENU_PAD..MENU_PAD + 4).contains(&first),
            "ink starts at {first} of {}",
            f.w
        );
        assert!(
            (right - 4..=right).contains(&last),
            "ink ends at {last} of {}",
            f.w
        );
    }
}

#[test]
fn a_long_label_is_set_as_large_as_a_short_one() {
    let tall = |f: &UndoFace| {
        (0..f.h)
            .filter(|&y| (0..f.w).any(|x| inked(f, x, y)))
            .count()
    };
    let long = tall(&quick_label_face(QuickRow::FastForwardSound, true));
    let short = tall(&quick_label_face(QuickRow::Rumble, true));
    assert!(long + 1 >= short, "{long} rows of ink against {short}");
}

#[test]
fn the_fast_forward_row_offers_off_and_the_five_speeds_the_card_can_hold() {
    assert_eq!(FF_SPEEDS, [0, 6, 8, 12, 16, 24]);
    assert_eq!(
        FF_SPEEDS.map(QuickValue::speed),
        [
            Some(QuickValue::Off),
            Some(QuickValue::Speed1_5),
            Some(QuickValue::Speed2),
            Some(QuickValue::Speed3),
            Some(QuickValue::Speed4),
            Some(QuickValue::Speed6),
        ]
    );
    for other in [1, 2, 3, 4, 5, 7, 9, 28, 255] {
        assert_eq!(
            QuickValue::speed(other),
            None,
            "{other}x is not a value the row has"
        );
    }
}

#[test]
fn the_run_ahead_row_offers_off_and_one_frame() {
    assert_eq!(
        [0, 1].map(QuickValue::frames),
        [Some(QuickValue::Off), Some(QuickValue::Frames1)]
    );
    for other in [2, 3, 255] {
        assert_eq!(
            QuickValue::frames(other),
            None,
            "{other} frames is not a value the row has"
        );
    }
}

#[test]
fn the_rows_run_in_the_order_the_user_chose() {
    assert_eq!(
        QuickRow::MAIN.map(QuickRow::label),
        [
            "General",
            "Screen",
            "Gameplay",
            "Network",
            "Online",
            "Cart Studio",
            "Playtime",
            "Power",
            "About"
        ]
    );
    assert_eq!(
        QuickRow::GENERAL.map(QuickRow::label),
        [
            "Battery Display",
            "Boot Logo",
            "Clock",
            "Contrast",
            "Game Titles",
            "Haptics",
            "Menu Sounds",
            "Recents",
            "Saturation",
            "Show Hidden Games",
            "Sound on TV",
            "Stick LED",
            "Stick LED Color",
            "Stick LED Sequence",
            "Theme",
            "Wallpaper",
            "Wallpaper Tint",
            "Date & Time",
            "Time Zone",
            "Kiosk Mode",
        ]
    );
    let screens: Vec<&str> = QuickRow::screen_page()
        .into_iter()
        .map(QuickRow::label)
        .collect();
    // The Game Boy family first, then every other system in the order of the shelves, including
    // Ports and Apps so any shelf can be hidden or shown from Screen.
    assert_eq!(screens.len(), Platform::COUNT);
    assert_eq!(
        screens[..13],
        [
            "Game Boy Advance",
            "Game Boy Color",
            "Game Boy",
            "Nintendo Entertainment System",
            "Super Nintendo",
            "Sega Genesis",
            "Sega Master System",
            "Sega Game Gear",
            "PC Engine",
            "Neo Geo Pocket",
            "WonderSwan",
            "Atari Lynx",
            "PlayStation"
        ]
    );
    assert_eq!(
        QuickRow::screen_of(Platform::Gba)
            .into_iter()
            .map(QuickRow::label)
            .collect::<Vec<_>>(),
        [
            "Bezel",
            "Color Correction",
            "Frame Blending",
            "Scale",
            "Shader",
            "Stretch",
            "Shader Parameters"
        ]
    );
    assert_eq!(
        QuickRow::screen_of(Platform::Gbc)
            .into_iter()
            .map(QuickRow::label)
            .collect::<Vec<_>>(),
        [
            "Bezel",
            "Color Correction",
            "Frame Blending",
            "Scale",
            "Shader",
            "Stretch",
            "Shader Parameters"
        ]
    );
    assert_eq!(
        QuickRow::screen_of(Platform::Gb)
            .into_iter()
            .map(QuickRow::label)
            .collect::<Vec<_>>(),
        [
            "Bezel",
            "Color Correction",
            "Frame Blending",
            "Palettes",
            "Scale",
            "Shader",
            "Stretch",
            "Shader Parameters"
        ]
    );
    assert_eq!(
        QuickRow::GAME.map(QuickRow::label),
        [
            "Auto Save on Eject",
            "D-Pad as Stick",
            "Disc",
            "Fast Forward",
            "Fast Forward Sound",
            "Hardcore Achievements",
            "Left Stick as D-Pad",
            "Rewind",
            "Rumble",
            "Run-Ahead",
            "Show FPS",
            "Turbo Buttons",
            "Controls"
        ]
    );
    let opens: Vec<QuickRow> = QuickRow::ALL.into_iter().filter(|r| r.opens()).collect();
    assert_eq!(
        opens,
        [
            QuickRow::Screen,
            QuickRow::DateTime,
            QuickRow::TimeZone,
            QuickRow::About,
            QuickRow::Game,
            QuickRow::General,
            QuickRow::Resume,
            QuickRow::States,
            QuickRow::Settings,
            QuickRow::ExitGame,
            QuickRow::PlayScreen,
            QuickRow::PlayGameplay,
            QuickRow::ShaderParams,
            QuickRow::Network,
            QuickRow::WifiNetworks,
            QuickRow::BtDevices,
            QuickRow::Services,
            QuickRow::Updates,
            QuickRow::Cores,
            QuickRow::GameArt,
            QuickRow::Romm,
            QuickRow::StickLedSequence,
            QuickRow::Power,
            QuickRow::Restart,
            QuickRow::ShutDown,
            QuickRow::Reload,
            QuickRow::Achievements,
            QuickRow::TrophyRoom,
            QuickRow::Playtime,
            QuickRow::CartStudio,
            QuickRow::Retroshelf,
            QuickRow::Kiosk,
            QuickRow::Cast,
            QuickRow::PlayCast,
            QuickRow::Controls,
            QuickRow::Upload,
            QuickRow::Online,
            QuickRow::Hostname,
            QuickRow::Bios,
            QuickRow::Cheats,
            QuickRow::SaveBackups,
        ]
        .into_iter()
        .chain(
            Platform::ALL
                .into_iter()
                .filter(|p| !matches!(p, Platform::Ports | Platform::Apps))
                .map(QuickRow::ScreenOf),
        )
        .chain(Platform::ALL.map(QuickRow::ShaderParamsOf))
        .collect::<Vec<_>>()
    );
    for page in [
        &QuickRow::MAIN[..],
        &QuickRow::screen_page()[..],
        &QuickRow::GAME[..],
        &QuickRow::GENERAL[..],
        &QuickRow::NETWORK[..],
        &QuickRow::ONLINE[..],
        &QuickRow::PLAY[..],
        &QuickRow::SETTINGS[..],
        &QuickRow::PLAY_SCREEN[..],
        &QuickRow::screen_of(Platform::Gba)[..],
        &QuickRow::screen_of(Platform::Gbc)[..],
        &QuickRow::screen_of(Platform::Gb)[..],
    ] {
        for &row in page {
            assert_eq!(row.page(), page, "{row:?}");
        }
    }
}

#[test]
fn settings_list_what_left_and_right_change_by_name_then_what_opens() {
    for page in [
        &QuickRow::GENERAL[..],
        &QuickRow::GAME[..],
        &QuickRow::NETWORK[..],
        &QuickRow::ONLINE[..],
        &QuickRow::POWER[..],
        &QuickRow::PLAY_SCREEN[..],
        &QuickRow::screen_of(Platform::Gba)[..],
        &QuickRow::screen_of(Platform::Gb)[..],
        &QuickRow::screen_of(Platform::PlayStation)[..],
    ] {
        let page: Vec<_> = page
            .iter()
            .copied()
            // Conditional sub-row anchored directly beneath Stick LED.
            .filter(|r| *r != QuickRow::StickLedSequence)
            .collect();
        let flips = page.iter().take_while(|r| !r.opens()).count();
        assert!(page[flips..].iter().all(|r| r.opens()), "{page:?}");
        let names: Vec<_> = page[..flips].iter().map(|r| r.label()).collect();
        let mut sorted = names.clone();
        sorted.sort();
        assert_eq!(names, sorted);
    }
}

#[test]
fn a_hidden_row_is_stepped_over_and_takes_no_place() {
    let hidden = [QuickRow::WallpaperTint];
    assert_eq!(QuickRow::Wallpaper.down(&hidden), QuickRow::DateTime);
    assert_eq!(QuickRow::DateTime.up(&hidden), QuickRow::Wallpaper);
    assert_eq!(QuickRow::BatteryDisplay.up(&hidden), QuickRow::Kiosk);
    assert_eq!(QuickRow::DateTime.position(&hidden), 16);
    assert_eq!(QuickRow::Wallpaper.down(&[]), QuickRow::WallpaperTint);
    assert_eq!(QuickRow::DateTime.position(&[]), 17);
    assert_eq!(
        slot_ui::quick_row_top_at(QuickRow::DateTime, QuickRow::DateTime, &hidden)
            - slot_ui::quick_row_top_at(QuickRow::Wallpaper, QuickRow::DateTime, &hidden),
        slot_ui::QUICK_PITCH
    );
}

#[test]
fn the_values_read_as_the_menu_prints_them() {
    assert_eq!(
        QuickValue::ALL.map(QuickValue::text),
        [
            "1.5×",
            "2×",
            "3×",
            "4×",
            "6×",
            "On",
            "Off",
            "LCD3x",
            "Grid",
            "Dot",
            "Simpletex",
            "1 Frame",
            "Dark",
            "Light",
            "Show",
            "Hide",
            "25%",
            "45%",
            "65%",
            "Disc 1",
            "Disc 2",
            "Disc 3",
            "Disc 4",
            "Disc 5",
            "24-Hour",
            "12-Hour",
            "Both",
            "Icon",
            "Percentage",
            "1",
            "2",
            "3",
            "4",
            "5",
            "6",
            "7",
            "8",
            "9",
            "Mix",
            "Ghosting",
            "SP Screen",
            "Integer",
            "Fit",
            "Full Screen",
            "Classic",
            "1 min",
            "3 min",
            "5 min",
            "10 min",
            "30 min",
            "Never",
            "Rainbow",
            "Cycle",
            "Solid",
            "Breath",
            "Pulse",
            "Reactive",
            "Custom Cycle",
            "Ice",
            "White",
            "Red",
            "Orange",
            "Amber",
            "Green",
            "Cyan",
            "Blue",
            "Purple",
            "Magenta",
            "Warm",
            "Custom",
        ]
    );
    assert_eq!(QuickValue::disc(0), Some(QuickValue::Disc1));
    assert_eq!(QuickValue::disc(4), Some(QuickValue::Disc5));
    assert_eq!(QuickValue::disc(5), None);
    assert_eq!(QuickValue::flag(true), QuickValue::On);
    assert_eq!(QuickValue::flag(false), QuickValue::Off);
}

#[test]
fn the_date_and_time_read_as_a_month_a_day_and_the_carousels_24_hour_clock() {
    let at = |stamp: &str| date_time_text(parse_stamp(stamp).expect("a stamp"));
    assert_eq!(at("2026-09-15_16-35-00"), "SEP 15 16:35");
    assert_eq!(at("2027-01-05_04-07-59"), "JAN 5 04:07");
}

#[test]
fn a_picker_for_a_set_clock_starts_at_the_local_time_and_its_offset() {
    let utc = parse_stamp("2026-09-15_21-35-42").expect("a stamp");
    let p = ClockPicker::local(utc, -300);
    assert_eq!(p.offset_min(), -300);
    assert_eq!(
        p.secs(),
        utc - 42,
        "the picker does not show the minute it was opened in"
    );
    assert!(p.text().starts_with("2026-09-15 16:35"), "{}", p.text());
}

#[test]
fn a_value_is_grey_until_its_row_is_in_hand() {
    let inkiest = |lit| {
        let f = value_face("4×", lit);
        f.rgba
            .chunks(4)
            .max_by_key(|p| p[3])
            .map(|p| [p[0], p[1], p[2]])
            .expect("an empty face")
    };
    assert_eq!(inkiest(true), [0xf6, 0xf4, 0xef]);
    assert_eq!(inkiest(false), [0x9a, 0x9a, 0xa4]);
}

#[test]
fn the_arrows_are_faces_the_height_of_a_value() {
    for right in [false, true] {
        let caret = quick_caret_face(right);
        assert!(
            caret.w > 0 && caret.rgba.chunks(4).any(|p| p[3] > 0),
            "an empty arrow"
        );
        assert_eq!(caret.h, value_face("On", true).h);
    }
}

#[test]
fn the_two_carets_point_different_ways() {
    assert_ne!(
        slot_ui::quick_caret_face(false).rgba,
        slot_ui::quick_caret_face(true).rgba,
        "a caret glyph is missing from the symbols font"
    );
}

#[test]
fn the_pointer_is_a_crisp_pixel_arrow_in_the_menus_ink() {
    let p = slot_ui::quick_pointer_face();
    assert_eq!(p.w, 32);
    let opaque: Vec<&[u8]> = p.rgba.chunks(4).filter(|c| c[3] > 0).collect();
    assert!(!opaque.is_empty(), "an empty pointer");
    assert!(
        opaque.iter().all(|c| c == &[0xf6, 0xf4, 0xef, 0xff]),
        "the pointer is not one solid colour"
    );
    assert!(
        p.rgba.chunks(4).all(|c| c[3] == 0 || c[3] == 0xff),
        "the arrow was smoothed, not drawn in pixels"
    );
}

#[test]
fn a_label_is_grey_until_its_row_is_in_hand() {
    let inkiest = |lit| {
        let f = quick_label_face(QuickRow::Rumble, lit);
        f.rgba
            .chunks(4)
            .max_by_key(|p| p[3])
            .map(|p| [p[0], p[1], p[2]])
            .expect("an empty face")
    };
    assert_eq!(inkiest(true), [0xf6, 0xf4, 0xef]);
    assert_eq!(inkiest(false), [0x9a, 0x9a, 0xa4]);
}

#[test]
fn the_in_game_pages_hold_their_rows_in_order() {
    assert_eq!(
        QuickRow::PLAY,
        [
            QuickRow::Resume,
            QuickRow::States,
            QuickRow::SaveBackups,
            QuickRow::Cheats,
            QuickRow::Settings,
            QuickRow::PlayCast,
            QuickRow::ExitGame
        ]
    );
    assert_eq!(
        QuickRow::SETTINGS,
        [QuickRow::PlayScreen, QuickRow::PlayGameplay]
    );
    assert_eq!(
        QuickRow::PLAY_SCREEN,
        [
            QuickRow::Bezel,
            QuickRow::ColourCorrection,
            QuickRow::PlayContrast,
            QuickRow::Blending,
            QuickRow::Palette,
            QuickRow::PlaySaturation,
            QuickRow::Scale,
            QuickRow::Shader,
            QuickRow::Stretch,
            QuickRow::ShaderParams
        ]
    );
    for row in QuickRow::PLAY {
        assert_eq!(row.parent_in_game(), None, "{row:?}");
    }
}

#[test]
fn in_game_pages_climb_back_through_settings() {
    assert_eq!(QuickRow::Settings.child(), Some(QuickRow::PlayScreen));
    assert_eq!(QuickRow::PlayScreen.child(), Some(QuickRow::Bezel));
    assert_eq!(QuickRow::PlayGameplay.child(), Some(QuickRow::EjectSave));
    assert_eq!(
        QuickRow::Shader.parent_in_game(),
        Some(QuickRow::PlayScreen)
    );
    assert_eq!(
        QuickRow::PlayGameplay.parent_in_game(),
        Some(QuickRow::Settings)
    );
    assert_eq!(
        QuickRow::Rumble.parent_in_game(),
        Some(QuickRow::PlayGameplay)
    );
    assert_eq!(QuickRow::Rumble.parent(), Some(QuickRow::Game));
}

#[test]
fn in_game_rows_read_as_the_menu_shows_them() {
    let labels = [
        (QuickRow::Resume, "Resume"),
        (QuickRow::States, "States"),
        (QuickRow::Settings, "Settings"),
        (QuickRow::ExitGame, "Exit Game"),
        (QuickRow::PlayScreen, "Screen"),
        (QuickRow::PlayGameplay, "Gameplay"),
        (QuickRow::Shader, "Shader"),
        (QuickRow::ColourCorrection, "Color Correction"),
        (QuickRow::Palette, "Palette"),
    ];
    for (row, label) in labels {
        assert_eq!(row.label(), label);
    }
    for row in QuickRow::PLAY.into_iter().chain(QuickRow::SETTINGS) {
        assert!(row.centred(), "{row:?}");
    }
    for row in QuickRow::PLAY_SCREEN {
        assert_eq!(row.opens(), row == QuickRow::ShaderParams, "{row:?}");
        assert!(!row.centred(), "{row:?}");
    }
    assert!(QuickRow::General.centred());
    assert!(!QuickRow::Rumble.centred());
}

#[test]
fn a_hidden_palette_and_bezel_are_stepped_over() {
    let hidden = [
        QuickRow::ShaderParams,
        QuickRow::Palette,
        QuickRow::Bezel,
        QuickRow::Scale,
        QuickRow::Stretch,
    ];
    assert_eq!(
        QuickRow::Shader.shown(&hidden),
        vec![
            QuickRow::ColourCorrection,
            QuickRow::PlayContrast,
            QuickRow::Blending,
            QuickRow::PlaySaturation,
            QuickRow::Shader
        ]
    );
    assert_eq!(QuickRow::Blending.down(&hidden), QuickRow::PlaySaturation);
}

#[test]
fn screen_opens_a_page_per_console_and_each_backs_out_to_its_console() {
    assert_eq!(
        QuickRow::Screen.child(),
        Some(QuickRow::ScreenOf(Platform::Gba))
    );
    for (console, page) in [
        (
            QuickRow::ScreenOf(Platform::Gba),
            &QuickRow::screen_of(Platform::Gba)[..],
        ),
        (
            QuickRow::ScreenOf(Platform::Gbc),
            &QuickRow::screen_of(Platform::Gbc)[..],
        ),
        (
            QuickRow::ScreenOf(Platform::Gb),
            &QuickRow::screen_of(Platform::Gb)[..],
        ),
    ] {
        assert_eq!(console.parent(), Some(QuickRow::Screen));
        assert_eq!(console.child(), Some(page[0]));
        for &row in page {
            assert_eq!(row.parent(), Some(console), "{row:?}");
        }
    }
    assert!(!QuickRow::ScreenOf(Platform::Gb).centred());
    assert!(!QuickRow::ShaderOf(Platform::Gb).centred());
    assert_eq!(QuickRow::ScreenOf(Platform::Apps).child(), None);
    assert!(!QuickRow::ScreenOf(Platform::Apps).opens());
    assert_eq!(QuickRow::ScreenOf(Platform::Ports).child(), None);
    assert!(!QuickRow::ScreenOf(Platform::Ports).opens());
}

#[test]
fn screen_rows_in_game_sit_in_a_panel_at_the_bottom() {
    let hidden = [
        QuickRow::ShaderParams,
        QuickRow::Palette,
        QuickRow::Scale,
        QuickRow::Stretch,
    ];
    let bezel = slot_ui::quick_row_top(QuickRow::Bezel, &hidden);
    let colour = slot_ui::quick_row_top(QuickRow::ColourCorrection, &hidden);
    assert_eq!(colour - bezel, slot_ui::QUICK_PITCH);
    // Anchored at the bottom: fewer rows leave the last one where it was.
    assert_eq!(
        slot_ui::quick_row_top(QuickRow::Shader, &hidden),
        slot_ui::quick_row_top(
            QuickRow::Shader,
            &[
                QuickRow::ShaderParams,
                QuickRow::Palette,
                QuickRow::Scale,
                QuickRow::Stretch,
                QuickRow::Bezel,
            ]
        )
    );
    assert!(slot_ui::quick_row_top(QuickRow::EjectSave, &[]) < bezel);
}

#[test]
fn the_wallpaper_tint_reads_as_how_much_it_darkens() {
    assert_eq!(
        [QuickValue::Low, QuickValue::Medium, QuickValue::High].map(QuickValue::text),
        ["25%", "45%", "65%"]
    );
}

#[test]
fn a_page_too_long_for_the_screen_scrolls_with_the_chosen_row() {
    let page = QuickRow::screen_page();
    assert!(page.len() > slot_ui::QUICK_ROWS_MAX);
    let top_of = |row, chosen| slot_ui::quick_row_top_at(row, chosen, &[]);
    let first = page[0];
    let last = *page.last().unwrap();
    assert!(
        top_of(last, first) > top_of(page[slot_ui::QUICK_ROWS_MAX - 1], first),
        "the last row is not below the window while the first is chosen"
    );
    assert_eq!(
        top_of(first, first),
        top_of(page[page.len() - slot_ui::QUICK_ROWS_MAX], last),
        "choosing the last row did not scroll the page's tail into the first row's place"
    );
    let bottom = top_of(last, last) + slot_ui::QUICK_PITCH;
    assert!(
        bottom <= 427.0,
        "the chosen last row runs into the legends at {bottom}"
    );
}

#[test]
fn a_system_without_colour_correction_has_no_row_for_it() {
    assert!(
        !QuickRow::screen_of(Platform::Nes).contains(&QuickRow::ColourCorrectionOf(Platform::Nes))
    );
    assert!(
        QuickRow::screen_of(Platform::Gba).contains(&QuickRow::ColourCorrectionOf(Platform::Gba))
    );
}

#[test]
fn screen_platform_labels_clear_the_show_hide_column() {
    let pad = slot_ui::MENU_PAD as f32;
    let right = slot_ui::OUT_W as f32 - slot_ui::QUICK_EDGE;
    let show_left = right - (value_face("Show", true).w as f32 - 2.0 * pad);
    for p in Platform::ALL {
        let face = quick_label_face(QuickRow::ScreenOf(p), true);
        let label_right = slot_ui::QUICK_LABEL_X + (face.w as f32 - 2.0 * pad);
        assert!(
            label_right + 16.0 <= show_left,
            "{p:?} label ({label_right:.1}) collides with Show column ({show_left:.1})"
        );
    }
}
