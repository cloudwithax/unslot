mod common;

use common::tmp_root;
use slot_store::{
    atomic_write, read_slot_state, write_slot_state, Appearance, BatteryDisplay, BezelPick,
    Blending, GbPalette, Platform, Recent, Screen, Shader, SlotState, WallpaperPick, WallpaperTint,
    FF_SPEEDS, FF_SPEED_DEFAULT,
};
use tempfile::tempdir;

/// The screens of a state whose Game Boy family is set as given, every other platform at its
/// default.
fn game_boy_first(family: [Screen; 3]) -> [Screen; Platform::COUNT] {
    let mut screens = Platform::ALL.map(Screen::default_for);
    for (at, screen) in family.into_iter().enumerate() {
        screens[at] = screen;
    }
    screens
}

#[test]
fn atomic_write_leaves_no_partial_file_and_no_temp_behind() {
    let d = tempdir().unwrap();
    let p = d.path().join("x.bin");
    atomic_write(&p, b"first").unwrap();
    atomic_write(&p, &vec![7u8; 4_000_000]).unwrap();
    assert_eq!(std::fs::read(&p).unwrap().len(), 4_000_000);
    let strays: Vec<_> = std::fs::read_dir(d.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name() != "x.bin")
        .collect();
    assert!(strays.is_empty(), "temp files left behind: {strays:?}");
}

#[test]
fn a_name_the_card_accepts_is_a_name_that_can_be_written() {
    let d = tempdir().unwrap();
    for len in [8usize, 100, 200, 239, 240, 245, 250, 251] {
        let p = d.path().join(format!("{}.sav", "a".repeat(len)));
        if std::fs::write(&p, b"control").is_err() {
            continue;
        }
        atomic_write(&p, b"save")
            .unwrap_or_else(|e| panic!("{len} character name: {e}, and a plain write took it"));
        assert_eq!(std::fs::read(&p).unwrap(), b"save");
    }
}

#[test]
fn a_long_multibyte_name_is_written_rather_than_panicking() {
    let d = tempdir().unwrap();
    for pad in 0..3 {
        let p = d
            .path()
            .join(format!("{}{}.sav", "x".repeat(pad), "ポ".repeat(82)));
        if std::fs::write(&p, b"control").is_err() {
            continue;
        }
        atomic_write(&p, b"save")
            .unwrap_or_else(|e| panic!("a Japanese cart name, pad {pad}: {e}"));
        assert_eq!(std::fs::read(&p).unwrap(), b"save");
    }
}

#[test]
fn corrupt_slot_state_reads_as_default_rather_than_panicking() {
    let d = tmp_root();
    std::fs::write(d.path().join("Config/slot.state"), b"\x00\xff not json").unwrap();
    assert_eq!(read_slot_state(d.path()), SlotState::default());
}

#[test]
fn slot_state_round_trips_including_a_stem_with_an_equals_sign() {
    let d = tmp_root();
    let s = SlotState {
        cart: Some("Cheats = On".into()),
        brightness: 3,
        blue_light: 9,
        volume: 71,
        muted: true,
        clock_set: true,
        utc_offset_min: 0,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &s).unwrap();
    assert_eq!(read_slot_state(d.path()), s);
}

#[test]
fn a_slot_state_missing_a_key_reads_as_default_not_half_populated() {
    let d = tmp_root();
    std::fs::write(
        d.path().join("Config/slot.state"),
        "cart=Emerald\nbrightness=3\nblue_light=1\n",
    )
    .unwrap();
    assert_eq!(read_slot_state(d.path()), SlotState::default());
}

#[test]
fn an_out_of_range_level_reads_as_default() {
    let d = tmp_root();
    for body in [
        "cart=\nbrightness=10\nblue_light=1\nvolume=50\n",
        "cart=\nbrightness=3\nblue_light=10\nvolume=50\n",
        "cart=\nbrightness=3\nblue_light=1\nvolume=101\n",
    ] {
        std::fs::write(d.path().join("Config/slot.state"), body).unwrap();
        assert_eq!(
            read_slot_state(d.path()),
            SlotState::default(),
            "accepted {body:?}"
        );
    }
}

#[test]
fn a_saved_brightness_of_zero_boots_with_the_backlight_on() {
    let d = tmp_root();
    std::fs::write(
        d.path().join("Config/slot.state"),
        "cart=Emerald\nbrightness=0\nblue_light=1\nvolume=40\nmuted=0\nclock_set=1\nutc_offset_min=0\n",
    )
    .unwrap();
    let s = read_slot_state(d.path());
    assert_eq!(s.cart.as_deref(), Some("Emerald"), "the state was refused");
    assert_eq!(s.brightness, 1, "step 0 is the screen off");
}

#[test]
fn a_first_boot_is_neither_dark_nor_silent() {
    let d = tmp_root();
    let s = read_slot_state(d.path());
    assert!(s.cart.is_none());
    assert!(s.brightness > 0, "boots with the backlight off");
    assert!(s.volume > 0, "boots muted");
}

#[test]
fn slot_state_round_trips_a_negative_utc_offset() {
    let d = tmp_root();
    let s = SlotState {
        cart: None,
        brightness: 5,
        blue_light: 0,
        volume: 60,
        muted: false,
        clock_set: true,
        utc_offset_min: -450,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &s).unwrap();
    assert_eq!(read_slot_state(d.path()).utc_offset_min, -450);
}

#[test]
fn a_line_the_reader_does_not_know_is_skipped() {
    let d = tmp_root();
    std::fs::write(
        d.path().join("Config/slot.state"),
        "cart=Emerald\nbrightness=3\nfrom_a_later_build=7\nblue_light=1\nvolume=40\nmuted=1\n\
         no equals sign at all\nclock_set=1\nutc_offset_min=-300\n",
    )
    .unwrap();
    let s = read_slot_state(d.path());
    assert_eq!(
        s.cart.as_deref(),
        Some("Emerald"),
        "the file was thrown away"
    );
    assert_eq!(
        (
            s.brightness,
            s.blue_light,
            s.volume,
            s.muted,
            s.clock_set,
            s.utc_offset_min
        ),
        (3, 1, 40, true, true, -300)
    );
}

#[test]
fn a_first_boot_rumbles_and_fast_forwards_silently_at_the_default() {
    let s = SlotState::default();
    assert!(s.rumble, "boots with the motor off");
    assert_eq!(s.ff_speed, FF_SPEED_DEFAULT);
    assert!(!s.ff_sound, "boots with fast forward audible");
    assert!(
        !s.screen(Platform::Gba).colour_correction,
        "boots with the GBA picture tinted"
    );
    assert!(
        !s.screen(Platform::Gb).colour_correction,
        "boots with the Game Boy picture tinted"
    );
    assert_eq!(s.screen(Platform::Gba).shader, Shader::Grid);
    assert_eq!(s.screen(Platform::Gb).shader, Shader::Simpletex);
    assert_eq!(s.runahead, 0, "boots with run-ahead on");
}

#[test]
fn the_sp_frame_is_off_until_it_is_picked() {
    let d = tmp_root();
    assert_eq!(
        read_slot_state(d.path()).screen(Platform::Gba).bezel,
        BezelPick::Auto
    );
    // `ags-102` is what cards saved while it was every game's default: not a choice.
    assert_eq!(BezelPick::parse("ags-102"), BezelPick::Auto);
    assert_eq!(BezelPick::parse(""), BezelPick::Auto);
    assert_eq!(BezelPick::parse("none"), BezelPick::None);
    // Picked, it is kept.
    let mut state = SlotState::default();
    state.screen_mut(Platform::Gba).bezel = BezelPick::Ags102;
    write_slot_state(d.path(), &state).unwrap();
    let read = read_slot_state(d.path());
    assert_eq!(read.screen(Platform::Gba).bezel, BezelPick::Ags102);
    assert_eq!(read.screen(Platform::Gb).bezel, BezelPick::Auto);
}

#[test]
fn a_card_from_before_the_settings_keeps_all_its_values() {
    let d = tmp_root();
    std::fs::write(
        d.path().join("Config/slot.state"),
        "cart=Emerald\nbrightness=3\nblue_light=1\nvolume=40\nmuted=1\nclock_set=1\nutc_offset_min=-300\n",
    )
    .unwrap();
    assert_eq!(
        read_slot_state(d.path()),
        SlotState {
            sleep_after: 0,
            power_off_after: 3,
            boot_logo: "unslot".into(),
            cart: Some("Emerald".into()),
            cart_platform: None,
            brightness: 3,
            blue_light: 1,
            volume: 40,
            volume_hp: 40,
            muted: true,
            muted_hp: true,
            clock_set: true,
            utc_offset_min: -300,
            rumble: true,
            stick_led: slot_store::StickLedMode::Rainbow,
            stick_led_color: slot_store::StickLedColor::Ice,
            stick_led_sequence: slot_store::default_stick_led_sequence(),
            dpad_stick: false,
            show_fps: false,
            dim: 0,
            saturation: 0,
            contrast: 0,
            left_stick_dpad: true,
            auto_cores: false,
            art_asleep: false,
            hardcore: false,
            ff_speed: FF_SPEED_DEFAULT,
            ff_sound: false,
            screens: game_boy_first([
                Screen {
                    shader: Shader::Grid,
                    colour_correction: false,
                    blending: Blending::Off,
                    bezel: BezelPick::Auto,
                    custom_shader: None,
                },
                Screen {
                    shader: Shader::Simpletex,
                    colour_correction: false,
                    blending: Blending::Off,
                    bezel: BezelPick::Auto,
                    custom_shader: None,
                },
                Screen {
                    shader: Shader::Simpletex,
                    colour_correction: false,
                    blending: Blending::Off,
                    bezel: BezelPick::Auto,
                    custom_shader: None,
                },
            ]),
            eject_save: true,
            turbo: true,
            rewind: true,
            runahead: 0,
            gb_palettes: false,
            gb_palette: GbPalette::DEFAULT,
            appearance: Appearance::Dark,
            wallpaper: WallpaperPick::Default,
            wallpaper_tint: WallpaperTint::Off,
            show_recents: false,
            show_titles: false,
            show_hidden: false,
            battery_display: BatteryDisplay::Both,
            clock_12h: false,
            menu_sounds: true,
            haptics: true,
            tv_sound: true,
            wifi: false,
            bluetooth: false,
            ssh: true,
            samba: false,
            syncthing: false,
            tailscale: false,
            vpn: None,
            password: None,
            recents: Vec::new(),
            favorites: Vec::new(),
            shelf: None,
            shelf_cart: None,
            scale_gba: slot_store::Scale::default(),
            scale_gb: slot_store::Scale::default(),
            scale_gbc: slot_store::Scale::default(),
            stretches: [slot_store::Stretch::default(); Platform::COUNT],
            hidden_shelves: [false; Platform::COUNT],
        }
    );
}

#[test]
fn the_quick_menu_settings_round_trip_as_their_own_lines() {
    let d = tmp_root();
    let s = SlotState {
        clock_set: true,
        rumble: false,
        dpad_stick: true,
        show_fps: true,
        auto_cores: true,
        art_asleep: true,
        hardcore: true,
        ff_speed: 8,
        ff_sound: true,
        screens: game_boy_first([
            Screen {
                shader: Shader::Dot,
                colour_correction: true,
                blending: Blending::Ghosting,
                bezel: BezelPick::None,
                custom_shader: None,
            },
            Screen {
                shader: Shader::Off,
                colour_correction: false,
                blending: Blending::Mix,
                bezel: BezelPick::Default,
                custom_shader: None,
            },
            Screen {
                shader: Shader::Grid,
                colour_correction: true,
                blending: Blending::Off,
                bezel: BezelPick::File("Pocket.png".into()),
                custom_shader: Some("crt-easymode.glsl".into()),
            },
        ]),
        eject_save: false,
        turbo: false,
        rewind: false,
        runahead: 1,
        gb_palettes: true,
        gb_palette: GbPalette::parse("GBC Dark Green →A").unwrap(),
        wallpaper_tint: WallpaperTint::Medium,
        battery_display: BatteryDisplay::Percent,
        clock_12h: true,
        menu_sounds: false,
        haptics: false,
        tv_sound: false,
        wifi: true,
        bluetooth: true,
        ssh: false,
        samba: true,
        syncthing: true,
        tailscale: true,
        vpn: Some("home".into()),
        password: Some(" pass=word ".into()),
        shelf: Some("gba".into()),
        shelf_cart: Some(Recent {
            platform: Platform::Gba,
            stem: "Drill Dozer".into(),
        }),
        ..SlotState::default()
    };
    write_slot_state(d.path(), &s).unwrap();
    assert_eq!(read_slot_state(d.path()), s);
    let text = std::fs::read_to_string(d.path().join("Config/slot.state")).unwrap();
    for line in [
        "rumble=0",
        "dpad_stick=1",
        "show_fps=1",
        "auto_cores=1",
        "art_asleep=1",
        "hardcore=1",
        "menu_sounds=0",
        "haptics=0",
        "tv_sound=0",
        "ff_speed=2",
        "ff_sound=1",
        "colour_correction_gba=1",
        "colour_correction_gb=0",
        "shader_gba=dot",
        "shader_gb=off",
        "eject_save=0",
        "turbo=0",
        "rewind=0",
        "runahead=1",
        "gb_palettes=1",
        "gb_palette=GBC Dark Green →A",
        "appearance=dark",
        "wallpaper_tint=medium",
        "battery_display=percent",
        "wifi=1",
        "bluetooth=1",
        "bezel_gba=none",
        "bezel_gb=default",
        "bezel_gbc=Pocket.png",
        "colour_correction_gbc=1",
        "shader_gbc=grid",
        "shelf=gba",
        "shelf_cart=gba/Drill Dozer",
    ] {
        assert!(text.lines().any(|l| l == line), "no {line} in {text:?}");
    }
}

#[test]
fn a_run_ahead_the_row_does_not_offer_reads_as_off() {
    let d = tmp_root();
    let s = SlotState {
        clock_set: true,
        runahead: 1,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &s).unwrap();
    let path = d.path().join("Config/slot.state");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace("runahead=1", "runahead=9")).unwrap();
    assert_eq!(read_slot_state(d.path()).runahead, 0);
    assert!(
        read_slot_state(d.path()).clock_set,
        "the rest of the card was thrown away with it"
    );
}

#[test]
fn every_speed_the_row_offers_round_trips_as_its_multiple() {
    for (speed, text) in FF_SPEEDS.into_iter().zip(["0", "1.5", "2", "3", "4", "6"]) {
        let d = tmp_root();
        let s = SlotState {
            clock_set: true,
            ff_speed: speed,
            ..SlotState::default()
        };
        write_slot_state(d.path(), &s).unwrap();
        assert_eq!(read_slot_state(d.path()), s, "{text}x did not come back");
        let written = std::fs::read_to_string(d.path().join("Config/slot.state")).unwrap();
        let want = format!("ff_speed={text}");
        assert!(
            written.lines().any(|l| l == want),
            "no {want} in {written:?}"
        );
    }
}

#[test]
fn a_card_from_before_quarter_speeds_keeps_its_speed() {
    let d = tmp_root();
    let known = "cart=Emerald\nbrightness=3\nblue_light=1\nvolume=40\nmuted=0\nclock_set=1\nutc_offset_min=0\n";
    for (old, quarters) in [("2", 8), ("3", 12), ("4", 16), ("6", 24)] {
        std::fs::write(
            d.path().join("Config/slot.state"),
            format!("{known}ff_speed={old}\n"),
        )
        .unwrap();
        assert_eq!(read_slot_state(d.path()).ff_speed, quarters, "{old}x");
    }
    assert!(FF_SPEEDS.contains(&FF_SPEED_DEFAULT));
}

#[test]
fn an_out_of_range_setting_falls_back_to_its_default() {
    let d = tmp_root();
    let known = "cart=Emerald\nbrightness=3\nblue_light=1\nvolume=40\nmuted=0\nclock_set=1\nutc_offset_min=0\n";
    for bad in [
        "rumble=2\nff_speed=5\nff_sound=9\n",
        "rumble=\nff_speed=1\nff_sound=on\n",
        "rumble=-1\nff_speed=-1\nff_sound=-1\n",
        "ff_speed=x\n",
        "colour_correction=2\n",
        "colour_correction=\n",
        "colour_correction=Auto\n",
        "colour_correction_gba=2\n",
        "colour_correction_gb=on\n",
        "ff_speed=5\n",
        "ff_speed=7\n",
        "ff_speed=8\n",
        "ff_speed=255\n",
    ] {
        std::fs::write(d.path().join("Config/slot.state"), format!("{known}{bad}")).unwrap();
        let s = read_slot_state(d.path());
        assert_eq!(
            (
                s.rumble,
                s.ff_speed,
                s.ff_sound,
                s.screen(Platform::Gba).colour_correction,
                s.screen(Platform::Gb).colour_correction
            ),
            (true, FF_SPEED_DEFAULT, false, false, false),
            "accepted {bad:?}"
        );
        assert_eq!(
            (s.cart.as_deref(), s.brightness, s.volume, s.clock_set),
            (Some("Emerald"), 3, 40, true),
            "{bad:?} took the rest of the card with it"
        );
    }
}

#[test]
fn every_platform_round_trips_as_its_own_line() {
    for platform in Platform::ALL {
        let d = tmp_root();
        let s = SlotState {
            cart: Some("Tetris".into()),
            cart_platform: Some(platform),
            clock_set: true,
            ..SlotState::default()
        };
        write_slot_state(d.path(), &s).unwrap();
        assert_eq!(
            read_slot_state(d.path()),
            s,
            "{platform:?} did not come back"
        );
        let text = std::fs::read_to_string(d.path().join("Config/slot.state")).unwrap();
        let want = format!("cart_platform={}", platform.dir_name().to_lowercase());
        assert!(text.lines().any(|l| l == want), "no {want} in {text:?}");
    }
}

#[test]
fn an_empty_slot_writes_an_empty_platform() {
    let d = tmp_root();
    let s = SlotState {
        clock_set: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &s).unwrap();
    let text = std::fs::read_to_string(d.path().join("Config/slot.state")).unwrap();
    assert!(
        text.lines().any(|l| l == "cart_platform="),
        "no empty cart_platform line in {text:?}"
    );
    assert_eq!(read_slot_state(d.path()).cart_platform, None);
}

#[test]
fn an_unreadable_platform_reads_as_a_card_that_never_said() {
    let d = tmp_root();
    let known = "cart=Tetris\nbrightness=3\nblue_light=1\nvolume=40\nmuted=0\nclock_set=1\nutc_offset_min=0\n";
    for (line, want) in [
        ("cart_platform=\n", None),
        ("cart_platform=nes\n", Some(Platform::Nes)),
        ("cart_platform=gameboy\n", None),
        ("cart_platform=0\n", None),
        ("cart_platform=3ds\n", None),
        ("cart_platform=GBA\n", Some(Platform::Gba)),
        ("cart_platform=Gbc\n", Some(Platform::Gbc)),
    ] {
        std::fs::write(d.path().join("Config/slot.state"), format!("{known}{line}")).unwrap();
        let s = read_slot_state(d.path());
        assert_eq!(s.cart_platform, want, "read {line:?} wrong");
        assert_eq!(
            (s.cart.as_deref(), s.brightness, s.volume, s.clock_set),
            (Some("Tetris"), 3, 40, true),
            "{line:?} took the rest of the card with it"
        );
    }
}

#[test]
fn an_offset_outside_the_range_of_real_zones_reads_as_default() {
    let d = tmp_root();
    for body in [
        "cart=\nbrightness=5\nblue_light=0\nvolume=60\nmuted=0\nclock_set=1\nutc_offset_min=900\n",
        "cart=\nbrightness=5\nblue_light=0\nvolume=60\nmuted=0\nclock_set=1\nutc_offset_min=-780\n",
    ] {
        std::fs::write(d.path().join("Config/slot.state"), body).unwrap();
        assert_eq!(read_slot_state(d.path()), SlotState::default(), "{body}");
    }
}

#[test]
fn a_missing_or_unknown_palette_falls_back_to_dmg_green() {
    let d = tmp_root();
    let known = "cart=Emerald\nbrightness=3\nblue_light=1\nvolume=40\nmuted=0\nclock_set=1\nutc_offset_min=0\n";
    for bad in [
        "",
        "gb_palette=\n",
        "gb_palette=Purple\n",
        "gb_palettes=2\ngb_palette=dmg green\n",
    ] {
        std::fs::write(d.path().join("Config/slot.state"), format!("{known}{bad}")).unwrap();
        let s = read_slot_state(d.path());
        assert_eq!(
            s.cart.as_deref(),
            Some("Emerald"),
            "{bad:?} lost the other settings"
        );
        assert!(!s.gb_palettes, "{bad:?} turned palettes on");
        assert_eq!(s.gb_palette, GbPalette::DEFAULT, "{bad:?}");
    }
}

#[test]
fn a_card_with_one_colour_correction_setting_starts_both_systems_from_it() {
    let d = tmp_root();
    let known = "cart=Emerald\nbrightness=3\nblue_light=1\nvolume=40\nmuted=0\nclock_set=1\nutc_offset_min=0\n";
    for (old, want) in [
        ("colour_correction=1\n", true),
        ("colour_correction=0\n", false),
    ] {
        std::fs::write(d.path().join("Config/slot.state"), format!("{known}{old}")).unwrap();
        let s = read_slot_state(d.path());
        assert_eq!(
            (
                s.screen(Platform::Gba).colour_correction,
                s.screen(Platform::Gb).colour_correction
            ),
            (want, want),
            "{old:?}"
        );
    }
    std::fs::write(
        d.path().join("Config/slot.state"),
        format!("{known}colour_correction=1\ncolour_correction_gb=0\n"),
    )
    .unwrap();
    let s = read_slot_state(d.path());
    assert_eq!(
        (
            s.screen(Platform::Gba).colour_correction,
            s.screen(Platform::Gb).colour_correction
        ),
        (true, false),
        "the old line overrode a system's own setting"
    );
}

#[test]
fn a_wallpaper_tint_it_does_not_know_reads_as_off() {
    let d = tmp_root();
    let known = "cart=Emerald\nbrightness=3\nblue_light=1\nvolume=40\nmuted=0\nclock_set=1\nutc_offset_min=0\n";
    for (line, want) in [
        ("wallpaper_tint=high", WallpaperTint::High),
        ("wallpaper_tint=blinding", WallpaperTint::Off),
    ] {
        std::fs::write(
            d.path().join("Config/slot.state"),
            format!("{known}wallpaper=a.png\n{line}\n"),
        )
        .unwrap();
        let s = read_slot_state(d.path());
        assert_eq!(s.wallpaper, WallpaperPick::File("a.png".into()), "{line}");
        assert_eq!(s.wallpaper_tint, want, "{line}");
    }
}

#[test]
fn a_card_from_before_the_gbc_split_starts_gbc_from_the_gb_c_settings() {
    let d = tmp_root();
    let known = "cart=Emerald\nbrightness=3\nblue_light=1\nvolume=40\nmuted=0\nclock_set=1\nutc_offset_min=0\n";
    std::fs::write(
        d.path().join("Config/slot.state"),
        format!("{known}colour_correction_gb=1\nshader_gb=grid\n"),
    )
    .unwrap();
    let s = read_slot_state(d.path());
    assert_eq!(
        (
            s.screen(Platform::Gb).colour_correction,
            s.screen(Platform::Gb).shader
        ),
        (true, Shader::Grid)
    );
    assert_eq!(
        (
            s.screen(Platform::Gbc).colour_correction,
            s.screen(Platform::Gbc).shader
        ),
        (true, Shader::Grid)
    );
    std::fs::write(
        d.path().join("Config/slot.state"),
        format!("{known}colour_correction=1\n"),
    )
    .unwrap();
    assert!(
        read_slot_state(d.path())
            .screen(Platform::Gbc)
            .colour_correction
    );
    std::fs::write(
        d.path().join("Config/slot.state"),
        format!("{known}colour_correction_gb=1\nshader_gb=grid\ncolour_correction_gbc=0\nshader_gbc=off\n"),
    )
    .unwrap();
    let s = read_slot_state(d.path());
    assert_eq!(
        (
            s.screen(Platform::Gbc).colour_correction,
            s.screen(Platform::Gbc).shader
        ),
        (false, Shader::Off),
        "the GB settings overrode GBC's own"
    );
}

#[test]
fn every_platform_keeps_its_own_screen_lines() {
    let d = tmp_root();
    let mut s = SlotState {
        clock_set: true,
        ..SlotState::default()
    };
    for p in Platform::ALL {
        s.screen_mut(p).colour_correction = true;
        s.screen_mut(p).bezel = BezelPick::None;
    }
    write_slot_state(d.path(), &s).unwrap();
    let text = std::fs::read_to_string(d.path().join("Config/slot.state")).unwrap();
    for p in Platform::ALL {
        let key = p.key();
        for line in [
            format!("colour_correction_{key}=1"),
            format!("shader_{key}={}", p.spec().shader.name()),
            format!("bezel_{key}=none"),
        ] {
            assert!(text.lines().any(|l| l == line), "no {line} in {text:?}");
        }
    }
    assert_eq!(read_slot_state(d.path()), s);
}

#[test]
fn a_shader_a_platform_does_not_offer_reads_as_its_default() {
    let d = tmp_root();
    let known = "cart=Emerald
brightness=3
blue_light=1
volume=40
muted=0
clock_set=1
utc_offset_min=0
";
    std::fs::write(
        d.path().join("Config/slot.state"),
        format!(
            "{known}shader_gba=simpletex
shader_gb=dot
"
        ),
    )
    .unwrap();
    let s = read_slot_state(d.path());
    assert_eq!(s.screen(Platform::Gba).shader, Shader::Grid);
    assert_eq!(s.screen(Platform::Gb).shader, Shader::Simpletex);
}

#[test]
fn every_look_survives_a_save_and_a_read() {
    let d = tmp_root();
    let mut looks = slot_store::Appearance::choices(&["My Slot".into()]);
    looks.push(slot_store::Appearance::Own("own:odd".into()));
    for look in looks {
        let s = SlotState {
            appearance: look.clone(),
            clock_set: true,
            ..SlotState::default()
        };
        slot_store::write_slot_state(d.path(), &s).unwrap();
        assert_eq!(slot_store::read_slot_state(d.path()).appearance, look);
    }
}

#[test]
fn an_unknown_look_falls_back_to_dark() {
    assert_eq!(slot_store::Appearance::parse("tangerine"), None);
    assert_eq!(slot_store::Appearance::parse("own:"), None);
}

#[test]
fn a_temp_left_by_an_interrupted_write_is_swept_and_nothing_else() {
    let d = tempdir().unwrap();
    let deep = d.path().join("States/GBA/mgba/Emerald");
    std::fs::create_dir_all(&deep).unwrap();
    let stray = deep.join(".resume.state.4242.7.tmp");
    let mine = deep.join(format!(".resume.state.{}.0.tmp", std::process::id()));
    let keep = [
        deep.join("resume.state"),
        deep.join(".hidden.tmp"),
        deep.join("notes.4242.7.tmp"),
        d.path().join(".x.y.tmp"),
    ];
    for p in keep.iter().chain([&stray, &mine]) {
        std::fs::write(p, b"bytes").unwrap();
    }
    slot_store::sweep_temps(d.path());
    assert!(
        !stray.exists(),
        "a temp from an earlier run was left behind"
    );
    assert!(mine.exists(), "swept a temp this run may still be writing");
    for p in &keep {
        assert!(p.exists(), "swept {}", p.display());
    }
}

#[test]
fn stick_led_custom_color_and_sequence_round_trip() {
    let d = tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("Config")).unwrap();
    let state = SlotState {
        stick_led: slot_store::StickLedMode::CustomCycle,
        stick_led_color: slot_store::StickLedColor::Custom([0xFF, 0x66, 0x00]),
        stick_led_sequence: vec![[0x10, 0x20, 0x30], [0xAA, 0xBB, 0xCC], [0xFF, 0x00, 0x88]],
        ..SlotState::default()
    };
    write_slot_state(d.path(), &state).unwrap();
    let got = read_slot_state(d.path());
    assert_eq!(got.stick_led, slot_store::StickLedMode::CustomCycle);
    assert_eq!(
        got.stick_led_color,
        slot_store::StickLedColor::Custom([0xFF, 0x66, 0x00])
    );
    assert_eq!(
        got.stick_led_sequence,
        vec![[0x10, 0x20, 0x30], [0xAA, 0xBB, 0xCC], [0xFF, 0x00, 0x88]]
    );
}
