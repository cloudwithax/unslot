mod common;

use common::{
    app_booting_at, app_booting_with_clock, app_playing_in, tmp_root_with_carts, Clock,
    CLOCK_IS_SET,
};
use slot::app::{App, Phase};
use slot_input::{Action, Btn};
use slot_store::{
    read_slot_state, write_slot_state, Appearance, BezelPick, Platform, Shader, SlotState,
    SpColour, WallpaperPick,
};
use slot_ui::{
    Draw, Icon, QuickMenuFaces, QuickRow, QuickValue, TexId, HINT_EDGE, MENU_PAD, MOUTH_H, OUT_H,
    OUT_W, QUICK_EDGE, QUICK_LABEL_X, QUICK_ROWS_MAX,
};
use tempfile::TempDir;

fn on_carousel_with(state: SlotState) -> (TempDir, App, Clock) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..state
        },
    )
    .expect("write slot.state");
    let (a, clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert!(
        matches!(a.phase(), Phase::Shelf),
        "not on the carousel: {:?}",
        a.phase()
    );
    (d, a, clock)
}

fn on_carousel() -> (TempDir, App, Clock) {
    on_carousel_with(SlotState::default())
}

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

fn down_to(a: &mut App, row: QuickRow) {
    for _ in row.page() {
        if a.quick_menu() == Some(row) {
            break;
        }
        press(a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(row), "Down never reached {row:?}");
}

fn open_at(a: &mut App, row: QuickRow) {
    a.apply(Action::QuickMenu);
    let mut path = vec![row];
    while let Some(parent) = path.last().and_then(|r| r.parent()) {
        path.push(parent);
    }
    for (depth, step) in path.iter().rev().enumerate() {
        if depth > 0 {
            press(a, Btn::A);
        }
        for _ in 0..step.position(&a.hidden_rows()) {
            press(a, Btn::Down);
        }
    }
    assert_eq!(a.quick_menu(), Some(row), "the bar never reached {row:?}");
}

#[test]
fn menu_opens_the_quick_menu_with_its_top_row_selected_every_time() {
    let (_d, mut a, _) = on_carousel();
    a.apply(Action::QuickMenu);
    assert_eq!(a.quick_menu(), Some(QuickRow::MAIN[0]));
    press(&mut a, Btn::Down);
    a.apply(Action::QuickMenu);
    a.apply(Action::QuickMenu);
    assert_eq!(
        a.quick_menu(),
        Some(QuickRow::MAIN[0]),
        "the menu opened where it was last left"
    );
}

#[test]
fn menu_or_b_closes_it_back_onto_the_carousel_where_you_were() {
    for close in [Action::QuickMenu, Action::GbaDown(Btn::B)] {
        let (_d, mut a, _) = on_carousel();
        press(&mut a, Btn::Right);
        assert_eq!(
            a.selected_stem(),
            Some("Fusion"),
            "the carousel never moved"
        );
        a.apply(Action::QuickMenu);
        a.apply(close);
        assert!(
            matches!(a.phase(), Phase::Shelf),
            "{close:?} left {:?}",
            a.phase()
        );
        assert_eq!(a.selected_stem(), Some("Fusion"), "{close:?} lost the cart");
    }
}

#[test]
fn the_quick_menu_is_only_on_the_carousel() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = app_playing_in(d.path(), "Emerald");
    a.apply(Action::QuickMenu);
    assert!(
        matches!(a.phase(), Phase::Playing { .. }),
        "MENU raised the quick menu over a game: {:?}",
        a.phase()
    );
    assert_eq!(a.quick_menu(), None);
}

#[test]
fn wallpaper_cycles_none_random_default_blur_then_the_folder_and_saves() {
    let (d, mut a, _) = on_carousel();
    let dir = d.path().join("Wallpapers");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("b.png"), b"png").unwrap();
    std::fs::write(dir.join("Crt.png"), b"png").unwrap();
    std::fs::write(dir.join("a.png"), b"png").unwrap();
    open_at(&mut a, QuickRow::Wallpaper);
    assert_eq!(a.quick_menu(), Some(QuickRow::Wallpaper));
    assert_eq!(
        a.resolved_wallpaper(),
        WallpaperPick::Default,
        "a new card did not start on Default"
    );
    press(&mut a, Btn::Right);
    assert_eq!(a.resolved_wallpaper(), WallpaperPick::Blur);
    assert_eq!(a.resolved_wallpaper().label(), "DEFAULT BLUR");
    for name in ["a.png", "b.png", "Crt.png"] {
        press(&mut a, Btn::Right);
        assert_eq!(a.resolved_wallpaper(), WallpaperPick::File(name.into()));
    }
    press(&mut a, Btn::Right);
    assert_eq!(a.resolved_wallpaper(), WallpaperPick::None);
    assert_eq!(read_slot_state(d.path()).wallpaper, WallpaperPick::None);
    press(&mut a, Btn::Right);
    assert_eq!(a.resolved_wallpaper(), WallpaperPick::Random);
    assert_eq!(a.resolved_wallpaper().label(), "Random");
    assert_eq!(read_slot_state(d.path()).wallpaper, WallpaperPick::Random);
    press(&mut a, Btn::Right);
    assert_eq!(a.resolved_wallpaper(), WallpaperPick::Default);
    press(&mut a, Btn::Left);
    assert_eq!(a.resolved_wallpaper(), WallpaperPick::Random);
    press(&mut a, Btn::Left);
    assert_eq!(a.resolved_wallpaper(), WallpaperPick::None);
    press(&mut a, Btn::A);
    assert_eq!(
        a.quick_menu(),
        Some(QuickRow::Wallpaper),
        "wallpaper opened a page"
    );
}

fn random_card(names: &[&str]) -> TempDir {
    let (d, _, _) = on_carousel_with(SlotState {
        wallpaper: WallpaperPick::Random,
        ..SlotState::default()
    });
    let dir = d.path().join("Wallpapers");
    std::fs::create_dir_all(&dir).unwrap();
    for name in names {
        std::fs::write(dir.join(name), b"png").unwrap();
    }
    d
}

#[test]
fn random_shows_one_of_the_folder_and_keeps_it_for_the_boot() {
    let d = random_card(&["a.png", "b.png", "c.png"]);
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    let first = a.shown_wallpaper().expect("random showed nothing");
    assert!(
        ["a.png", "b.png", "c.png"].contains(&first.as_str()),
        "{first}"
    );
    for _ in 0..5 {
        assert_eq!(a.shown_wallpaper().as_deref(), Some(first.as_str()));
    }
}

#[test]
fn random_deals_every_wallpaper_once_before_a_repeat_across_boots() {
    let names = ["a.png", "b.png", "c.png"];
    let d = random_card(&names);
    let mut seen: Vec<String> = (0..names.len())
        .map(|_| {
            let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
            a.shown_wallpaper().expect("random showed nothing")
        })
        .collect();
    seen.sort();
    assert_eq!(seen, names);
}

#[test]
fn random_with_an_empty_folder_shows_the_default() {
    let d = random_card(&[]);
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert_eq!(a.resolved_wallpaper(), WallpaperPick::Random);
    assert_eq!(a.shown_wallpaper(), None);
}

#[test]
fn theme_switches_between_dark_and_light_and_saves() {
    let (d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::Theme);
    assert_eq!(a.quick_menu(), Some(QuickRow::Theme));
    assert_eq!(a.resolved_appearance(), Appearance::Dark);
    assert!(!a.light());
    press(&mut a, Btn::Right);
    assert_eq!(a.resolved_appearance(), Appearance::Light);
    assert!(a.light());
    assert_eq!(read_slot_state(d.path()).appearance, Appearance::Light);
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::Theme), "theme opened a page");
    press(&mut a, Btn::Left);
    assert_eq!(a.resolved_appearance(), Appearance::Dark);
    assert_eq!(read_slot_state(d.path()).appearance, Appearance::Dark);
}

#[test]
fn theme_goes_on_through_the_sp_colours_and_wraps() {
    let (d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::Theme);
    press(&mut a, Btn::Right);
    press(&mut a, Btn::Right);
    assert_eq!(a.resolved_appearance(), Appearance::Sp(SpColour::Graphite));
    assert!(!a.light(), "graphite is printed on in white");
    press(&mut a, Btn::Right);
    assert_eq!(a.resolved_appearance(), Appearance::Sp(SpColour::Platinum));
    assert!(a.light(), "platinum is printed on in black");
    assert_eq!(
        read_slot_state(d.path()).appearance,
        Appearance::Sp(SpColour::Platinum)
    );
    for _ in 0..3 {
        press(&mut a, Btn::Right);
    }
    assert_eq!(
        a.resolved_appearance(),
        Appearance::Sp(SpColour::PearlBlueDark)
    );
    press(&mut a, Btn::Right);
    assert_eq!(
        a.resolved_appearance(),
        Appearance::Dark,
        "no sets of your own, so it wraps"
    );
}

#[test]
fn a_slot_of_your_own_on_the_card_comes_after_the_sp_colours() {
    let (d, mut a, _) = on_carousel();
    let mine = d.path().join(slot::slot_skin::OWN).join("Atomic Purple");
    std::fs::create_dir_all(&mine).unwrap();
    std::fs::write(mine.join("slot_back.png"), b"png").unwrap();
    std::fs::write(mine.join("slot_front.png"), b"png").unwrap();
    // Without a front it is not a slot.
    std::fs::create_dir_all(d.path().join(slot::slot_skin::OWN).join("Half")).unwrap();
    open_at(&mut a, QuickRow::Theme);
    press(&mut a, Btn::Left);
    assert_eq!(
        a.resolved_appearance(),
        Appearance::Own("Atomic Purple".into())
    );
    assert_eq!(
        read_slot_state(d.path()).appearance,
        Appearance::Own("Atomic Purple".into())
    );
    std::fs::remove_dir_all(&mine).unwrap();
    assert_eq!(
        a.resolved_appearance(),
        Appearance::Dark,
        "a set taken off the card"
    );
}

#[test]
fn up_and_down_move_the_bar_and_wrap_at_the_ends() {
    let (_d, mut a, _) = on_carousel();
    a.apply(Action::QuickMenu);
    press(&mut a, Btn::Up);
    assert_eq!(
        a.quick_menu(),
        Some(QuickRow::About),
        "up from the top did not wrap to the bottom"
    );
    for want in [
        QuickRow::General,
        QuickRow::Screen,
        QuickRow::Game,
        QuickRow::Network,
        QuickRow::Online,
        QuickRow::CartStudio,
        QuickRow::Playtime,
        QuickRow::Power,
        QuickRow::About,
        QuickRow::General,
    ] {
        press(&mut a, Btn::Down);
        assert_eq!(a.quick_menu(), Some(want));
    }
}

#[test]
fn fast_forward_steps_through_its_speeds_wraps_at_both_ends_and_saves_each_one() {
    let (d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::FastForward);
    for (btn, want) in [
        (Btn::Left, 16),
        (Btn::Left, 12),
        (Btn::Left, 8),
        (Btn::Left, 6),
        (Btn::Left, 0),
        (Btn::Left, 24),
        (Btn::Right, 0),
        (Btn::Right, 6),
        (Btn::Right, 8),
        (Btn::Right, 12),
        (Btn::Right, 16),
        (Btn::Right, 24),
    ] {
        press(&mut a, btn);
        assert_eq!(a.ff_speed(), want, "{btn:?}");
        assert_eq!(read_slot_state(d.path()).ff_speed, want, "not on the card");
        assert_eq!(
            a.quick_value(QuickRow::FastForward),
            QuickValue::speed(want)
        );
    }
}

#[test]
fn run_ahead_steps_through_its_frames_wraps_at_both_ends_and_saves_each_one() {
    let (d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::RunAhead);
    assert_eq!(a.quick_value(QuickRow::RunAhead), Some(QuickValue::Off));
    for (btn, want) in [
        (Btn::Right, 1),
        (Btn::Right, 0),
        (Btn::Left, 1),
        (Btn::Left, 0),
    ] {
        press(&mut a, btn);
        assert_eq!(a.runahead(), want, "{btn:?}");
        assert_eq!(read_slot_state(d.path()).runahead, want, "not on the card");
        assert_eq!(a.quick_value(QuickRow::RunAhead), QuickValue::frames(want));
    }
}

#[test]
fn rumble_and_fast_forward_sound_flip_on_either_arrow_and_save() {
    let (d, mut a, _) = on_carousel();
    let card = |d: &TempDir| {
        let s = read_slot_state(d.path());
        (s.ff_sound, s.rumble)
    };
    open_at(&mut a, QuickRow::FastForwardSound);
    press(&mut a, Btn::Left);
    assert_eq!(card(&d), (true, true));
    assert_eq!(
        a.quick_value(QuickRow::FastForwardSound),
        Some(QuickValue::On)
    );
    press(&mut a, Btn::Right);
    assert_eq!(card(&d), (false, true));
    down_to(&mut a, QuickRow::Rumble);
    press(&mut a, Btn::Right);
    assert_eq!(card(&d), (false, false));
    assert!(!a.rumble_enabled());
    assert_eq!(a.quick_value(QuickRow::Rumble), Some(QuickValue::Off));
    press(&mut a, Btn::Left);
    assert_eq!(card(&d), (false, true));
}

#[test]
fn each_systems_colour_correction_flips_on_either_arrow_and_saves_alone() {
    let saved = |d: &TempDir| {
        let s = read_slot_state(d.path());
        (
            s.screen(Platform::Gba).colour_correction,
            s.screen(Platform::Gb).colour_correction,
            s.screen(Platform::Gbc).colour_correction,
        )
    };
    for row in [
        QuickRow::ColourCorrectionOf(Platform::Gba),
        QuickRow::ColourCorrectionOf(Platform::Gb),
        QuickRow::ColourCorrectionOf(Platform::Gbc),
    ] {
        let (d, mut a, _) = on_carousel();
        open_at(&mut a, row);
        assert_eq!(
            a.quick_value(row),
            Some(QuickValue::Off),
            "{row:?} did not open on the default, which is off"
        );
        for (btn, want) in [
            (Btn::Right, true),
            (Btn::Left, false),
            (Btn::Left, true),
            (Btn::Right, false),
        ] {
            press(&mut a, btn);
            let both = match row {
                QuickRow::ColourCorrectionOf(Platform::Gba) => (want, false, false),
                QuickRow::ColourCorrectionOf(Platform::Gb) => (false, want, false),
                _ => (false, false, want),
            };
            assert_eq!(saved(&d), both, "{row:?} {btn:?}");
            assert_eq!(a.quick_value(row), Some(QuickValue::flag(want)));
        }
    }
}

#[test]
fn a_hardcore_game_has_no_rewind_or_loaded_state_until_hardcore_is_turned_off() {
    let (d, mut a, _) = on_carousel();
    assert!(a.may_rewind() && a.may_load_state());
    open_at(&mut a, QuickRow::Hardcore);
    press(&mut a, Btn::Right);
    assert!(read_slot_state(d.path()).hardcore);
    assert!(a.wants_hardcore());
    assert!(
        a.may_rewind(),
        "turning hardcore on waits for the next game"
    );
    // As the session does when a game starts with it on.
    a.set_hardcore_game(true);
    assert!(!a.may_rewind(), "rewind in a hardcore game");
    assert!(!a.records_rewind(), "rewind recorded in a hardcore game");
    assert!(!a.may_load_state(), "a state loaded in a hardcore game");
    assert!(!a.take_softcore());
    press(&mut a, Btn::Left);
    assert!(!read_slot_state(d.path()).hardcore);
    assert!(a.may_rewind() && a.may_load_state());
    assert!(a.take_softcore(), "the tracker was not told");
    assert!(!a.take_softcore());
    press(&mut a, Btn::Right);
    assert!(
        a.may_rewind(),
        "hardcore back on mid-game, for a game now softcore"
    );
}

/// A game hardcore wants played for `wait` more frames before it pauses.
struct Waiting(std::sync::Arc<std::sync::atomic::AtomicU32>);

impl slot::persist::Snapshot for Waiting {
    fn state(&self) -> Option<Vec<u8>> {
        None
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        None
    }
    fn thumb(&self) -> Option<Vec<u8>> {
        None
    }
    fn load(&self, _: Vec<u8>) {}
    fn pause_wait(&self) -> u32 {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
}

#[test]
fn a_hardcore_game_pauses_only_when_it_has_been_played_long_enough() {
    let d = tmp_root_with_carts(&["Emerald"]);
    let wait = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(90));
    let mut a = common::app_playing_with(d.path(), "Emerald", Box::new(Waiting(wait.clone())));
    a.set_hardcore_game(true);
    a.apply(Action::QuickMenu);
    a.update(1.0);
    assert_eq!(a.in_game_menu(), None, "paused while hardcore wanted play");
    assert_eq!(
        a.cheevo_text().as_deref(),
        Some("Hardcore: play 2 more seconds before pausing")
    );
    wait.store(0, std::sync::atomic::Ordering::Relaxed);
    a.apply(Action::QuickMenu);
    a.update(1.0);
    assert!(a.in_game_menu().is_some());
}

#[test]
fn the_game_page_flips_eject_save_turbo_and_rewind_and_saves_each() {
    let (d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::Rewind);
    let card = |d: &TempDir| {
        let s = read_slot_state(d.path());
        (s.eject_save, s.turbo, s.rewind)
    };
    assert_eq!(card(&d), (true, true, true));
    press(&mut a, Btn::Right);
    assert_eq!(card(&d), (true, true, false));
    assert!(!a.may_rewind(), "rewind still offered with it off");
    down_to(&mut a, QuickRow::Turbo);
    press(&mut a, Btn::Left);
    assert_eq!(card(&d), (true, false, false));
    assert!(!a.turbo());
    down_to(&mut a, QuickRow::EjectSave);
    press(&mut a, Btn::Right);
    assert_eq!(card(&d), (false, false, false));
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::Game));
}

#[test]
fn screen_opens_a_page_of_its_own_and_b_comes_back_to_it() {
    let (_d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::Screen);
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::ScreenOf(Platform::Gba)));
    for want in [
        QuickRow::ScreenOf(Platform::Gbc),
        QuickRow::ScreenOf(Platform::Gb),
        QuickRow::ScreenOf(Platform::Apps),
        QuickRow::ScreenOf(Platform::Gba),
        QuickRow::ScreenOf(Platform::Gbc),
        QuickRow::ScreenOf(Platform::Gb),
    ] {
        press(&mut a, Btn::Down);
        assert_eq!(
            a.quick_menu(),
            Some(want),
            "the page did not wrap on itself"
        );
    }
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::BezelOf(Platform::Gb)));
    for want in [
        QuickRow::ColourCorrectionOf(Platform::Gb),
        QuickRow::BlendingOf(Platform::Gb),
        QuickRow::GbPalettes,
        QuickRow::ScaleOf(Platform::Gb),
        QuickRow::ShaderOf(Platform::Gb),
        QuickRow::StretchOf(Platform::Gb),
        QuickRow::BezelOf(Platform::Gb),
    ] {
        press(&mut a, Btn::Down);
        assert_eq!(
            a.quick_menu(),
            Some(want),
            "the page did not wrap on itself"
        );
    }
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::ScreenOf(Platform::Gb)));
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::Screen));
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), None);
}

#[test]
fn each_platform_keeps_its_own_shader_wraps_and_starts_on_grid_and_simpletex() {
    let (d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::ShaderOf(Platform::Gba));
    assert_eq!(
        a.quick_value(QuickRow::ShaderOf(Platform::Gba)),
        Some(QuickValue::Grid)
    );
    assert_eq!(
        a.quick_value(QuickRow::ShaderOf(Platform::Gb)),
        Some(QuickValue::Simpletex)
    );
    for (btn, want, shown) in [
        (Btn::Right, Shader::Dot, QuickValue::Dot),
        (Btn::Right, Shader::Off, QuickValue::Off),
        (Btn::Left, Shader::Dot, QuickValue::Dot),
        (Btn::Left, Shader::Grid, QuickValue::Grid),
        (Btn::Left, Shader::Lcd3x, QuickValue::Lcd3x),
        (Btn::Left, Shader::Off, QuickValue::Off),
    ] {
        press(&mut a, btn);
        assert_eq!(
            a.quick_value(QuickRow::ShaderOf(Platform::Gba)),
            Some(shown),
            "{btn:?}"
        );
        assert_eq!(
            read_slot_state(d.path()).screen(Platform::Gba).shader,
            want,
            "{btn:?} never reached the card"
        );
    }
    assert_eq!(
        read_slot_state(d.path()).screen(Platform::Gb).shader,
        Shader::Simpletex
    );
    while a.quick_menu().is_some() {
        press(&mut a, Btn::B);
    }
    open_at(&mut a, QuickRow::ShaderOf(Platform::Gb));
    press(&mut a, Btn::Left);
    assert_eq!(
        read_slot_state(d.path()).screen(Platform::Gb).shader,
        Shader::Grid
    );
    assert_eq!(
        read_slot_state(d.path()).screen(Platform::Gba).shader,
        Shader::Off
    );
    assert_eq!(
        a.quick_value(QuickRow::ShaderOf(Platform::Gbc)),
        Some(QuickValue::Simpletex)
    );
    while a.quick_menu().is_some() {
        press(&mut a, Btn::B);
    }
    open_at(&mut a, QuickRow::ShaderOf(Platform::Gbc));
    press(&mut a, Btn::Right);
    let s = read_slot_state(d.path());
    assert_eq!(
        (
            s.screen(Platform::Gba).shader,
            s.screen(Platform::Gb).shader,
            s.screen(Platform::Gbc).shader
        ),
        (Shader::Off, Shader::Grid, Shader::Off)
    );
}

#[test]
fn colour_correction_leaves_the_settings_around_it_alone() {
    let (d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::ColourCorrectionOf(Platform::Gba));
    press(&mut a, Btn::Right);
    let s = read_slot_state(d.path());
    assert!(
        s.screen(Platform::Gba).colour_correction,
        "the row never took"
    );
    assert!(
        !s.screen(Platform::Gb).colour_correction,
        "the Game Boy picture changed too"
    );
    assert_eq!(
        (s.ff_speed, s.ff_sound, s.rumble),
        (
            SlotState::default().ff_speed,
            SlotState::default().ff_sound,
            SlotState::default().rumble
        ),
        "the row reached a setting that is not its own"
    );
}

#[test]
fn the_arrows_change_nothing_on_a_row_that_opens() {
    let (d, mut a, _) = on_carousel();
    let before = std::fs::read(d.path().join("Config/slot.state")).expect("read slot.state");
    for row in [QuickRow::General, QuickRow::DateTime, QuickRow::About] {
        open_at(&mut a, row);
        press(&mut a, Btn::Left);
        press(&mut a, Btn::Right);
        assert_eq!(a.quick_menu(), Some(row), "an arrow left {row:?}");
        while a.quick_menu().is_some() {
            press(&mut a, Btn::B);
        }
    }
    assert_eq!(
        std::fs::read(d.path().join("Config/slot.state")).expect("read slot.state"),
        before,
        "an arrow on a row that opens wrote the card"
    );
}

#[test]
fn a_on_about_opens_the_label_and_b_comes_back_to_the_menu() {
    let (_d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::About);
    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::About), "{:?}", a.phase());
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::About));
}

#[test]
fn x_on_about_flips_between_sticker_and_system_info() {
    let (_d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::About);
    press(&mut a, Btn::A);
    assert!(!a.restarting(), "opening About restarted");
    assert!(!a.about_flipped());
    assert_eq!(a.about_flip_progress(), 0.0);

    // First X flips to the reverse System Info side.
    press(&mut a, Btn::X);
    assert!(!a.restarting(), "X on About should flip, not restart");
    assert!(a.about_flipped());
    a.update(0.18);
    assert!(a.about_flip_progress() > 0.0 && a.about_flip_progress() < 1.0);
    a.update(0.5);
    assert_eq!(a.about_flip_progress(), 1.0);

    // Second X flips smoothly back around to the front sticker.
    press(&mut a, Btn::X);
    assert!(!a.about_flipped());
    a.update(0.18);
    assert!(a.about_flip_progress() > 0.0 && a.about_flip_progress() < 1.0);
    a.update(0.5);
    assert_eq!(a.about_flip_progress(), 0.0);
}

#[test]
fn a_on_power_opens_sleep_shutdown_and_actions_and_b_comes_back() {
    let (_d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::Power);
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::PowerOffAfter));
    press(&mut a, Btn::Down);
    assert_eq!(a.quick_menu(), Some(QuickRow::SleepAfter));
    press(&mut a, Btn::Down);
    assert_eq!(a.quick_menu(), Some(QuickRow::Restart));
    press(&mut a, Btn::Down);
    assert_eq!(a.quick_menu(), Some(QuickRow::ShutDown));
    press(&mut a, Btn::Down);
    assert_eq!(a.quick_menu(), Some(QuickRow::Reload));
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::Power));
}

#[test]
fn a_on_restart_restarts() {
    let (_d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::Restart);
    press(&mut a, Btn::A);
    assert!(a.restarting() && !a.powering_off());
}

#[test]
fn a_on_shut_down_powers_off() {
    let (_d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::ShutDown);
    press(&mut a, Btn::A);
    assert!(a.powering_off() && !a.restarting());
}

#[test]
fn a_on_reload_shows_the_face_then_lets_slot_go() {
    let (_d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::Reload);
    press(&mut a, Btn::A);
    assert!(a.shutting_down() && !a.restarting() && !a.powering_off());
    assert!(!a.ready_to_reload(), "gone before the face was shown");
    a.tick_ms(60_000);
    assert!(a.ready_to_reload());
}

#[test]
fn the_about_footer_puts_flip_on_the_right() {
    let (_d, mut a, _) = on_carousel();
    fake_faces(&mut a);
    open_at(&mut a, QuickRow::About);
    assert!(!drawn(&frame(&a), 404), "Flip is on the menu");
    press(&mut a, Btn::A);
    let out = frame(&a);
    let (lx, ly, _) = legend_box(&out, 400);
    let (rx, ry, rw) = legend_box(&out, 404);
    assert_eq!(ly, ry);
    assert!(lx.abs() < 1.0, "Back is not on the left: {lx}");
    let right = rx + rw - HINT_EDGE as f32;
    assert!(
        (right - OUT_W as f32).abs() < 1.0,
        "Flip is not on the right: {right}"
    );
}

#[test]
fn a_on_date_and_time_opens_the_clock_at_the_time_it_already_has() {
    let (_d, mut a, _) = on_carousel_with(SlotState {
        utc_offset_min: -300,
        ..SlotState::default()
    });
    open_at(&mut a, QuickRow::DateTime);
    press(&mut a, Btn::A);
    let picker = a.picker().expect("A on Date & Time did not open the clock");
    assert_eq!(picker.offset_min(), -300, "the offset started over");
    assert_eq!(
        picker.secs(),
        CLOCK_IS_SET - CLOCK_IS_SET % 60,
        "the picker does not show the minute the clock is in"
    );
}

#[test]
fn confirming_the_clock_from_the_menu_sets_it_and_comes_back_to_the_menu() {
    let (d, mut a, clock) = on_carousel_with(SlotState {
        utc_offset_min: -300,
        ..SlotState::default()
    });
    open_at(&mut a, QuickRow::DateTime);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Up);
    for _ in 0..5 {
        press(&mut a, Btn::Right);
    }
    press(&mut a, Btn::Down);
    let changed = a.picker().expect("not on the clock").secs() - (CLOCK_IS_SET - CLOCK_IS_SET % 60);
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::DateTime), "{:?}", a.phase());
    assert_eq!(
        clock.get(),
        CLOCK_IS_SET + changed,
        "the platform clock was not set"
    );
    let s = read_slot_state(d.path());
    assert_eq!(s.utc_offset_min, -330, "the offset was not saved");
    assert!(s.clock_set);
}

#[test]
fn b_on_the_clock_from_the_menu_comes_back_without_changing_anything() {
    let (d, mut a, clock) = on_carousel_with(SlotState {
        utc_offset_min: -300,
        ..SlotState::default()
    });
    open_at(&mut a, QuickRow::DateTime);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Up);
    for _ in 0..5 {
        press(&mut a, Btn::Right);
    }
    press(&mut a, Btn::Down);
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::DateTime), "{:?}", a.phase());
    assert_eq!(clock.get(), CLOCK_IS_SET, "B set the clock");
    assert_eq!(
        read_slot_state(d.path()).utc_offset_min,
        -300,
        "B saved the offset"
    );
}

#[test]
fn the_first_boot_clock_still_has_no_way_back() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let (mut a, _) = app_booting_with_clock(d.path());
    press(&mut a, Btn::B);
    a.apply(Action::QuickMenu);
    assert!(
        matches!(a.phase(), Phase::SetClock { .. }),
        "left the first boot clock: {:?}",
        a.phase()
    );
}

#[test]
fn brightness_and_volume_still_answer_over_the_quick_menu() {
    let (d, mut a, _) = on_carousel();
    let icons: Vec<TexId> = (0..Icon::ALL.len())
        .map(|i| TexId::from_raw(700 + i))
        .collect();
    a.set_icon_faces(icons.clone());
    open_at(&mut a, QuickRow::FastForward);
    let before = read_slot_state(d.path());
    a.apply(Action::BrightnessUp);
    a.apply(Action::VolumeDown);
    a.flush_state();
    let after = read_slot_state(d.path());
    assert_eq!(
        (after.brightness, after.volume),
        (before.brightness + 1, before.volume - 5)
    );
    assert_eq!(
        a.quick_menu(),
        Some(QuickRow::FastForward),
        "a level moved the menu"
    );
    let out = frame(&a);
    assert!(
        out.iter()
            .any(|d| matches!(*d, Draw::Tex { tex, .. } if icons.contains(&tex))),
        "the level's bar is not drawn over the menu"
    );
}

fn fake_faces(a: &mut App) {
    let id = TexId::from_raw;
    a.set_quick_menu_faces(QuickMenuFaces {
        labels: (0..QuickRow::ALL.len())
            .map(|i| [(id(10_000 + i), 200, 40), (id(20_000 + i), 200, 40)])
            .collect(),
        pointer: (id(700), 32, 48),
        values: (0..QuickValue::ALL.len())
            .map(|i| [(id(200 + i), 60, 40), (id(210 + i), 60, 40)])
            .collect(),
        carets: [(id(300), 10, 40), (id(301), 10, 40)],
        legend: [
            (id(400), 70),
            (id(401), 110),
            (id(402), 80),
            (id(403), 90),
            (id(404), 85),
            (id(405), 75),
            (id(406), 75),
        ],
        legend_light: [
            (id(400), 70),
            (id(401), 110),
            (id(402), 80),
            (id(403), 90),
            (id(404), 85),
            (id(405), 75),
            (id(406), 75),
        ],
    });
    a.set_quick_clock_faces((id(500), 150, 40), (id(501), 150, 40));
}

fn label(row: QuickRow, lit: bool) -> usize {
    if lit {
        20_000 + row.index()
    } else {
        10_000 + row.index()
    }
}

fn value(v: QuickValue, lit: bool) -> usize {
    if lit {
        210 + v.index()
    } else {
        200 + v.index()
    }
}

fn frame(a: &App) -> Vec<Draw> {
    let mut out = Vec::new();
    a.draw(&mut out);
    out
}

fn placed(out: &[Draw], id: usize) -> Option<[f32; 4]> {
    out.iter().find_map(|d| match *d {
        Draw::Tex {
            x, y, w, h, tex, ..
        } if tex == TexId::from_raw(id) => Some([x, y, w, h]),
        _ => None,
    })
}

fn drawn(out: &[Draw], id: usize) -> bool {
    placed(out, id).is_some()
}

#[test]
fn the_carousel_menu_keeps_the_empty_footer_where_the_shelf_left_it() {
    let (_d, mut a, _) = on_carousel();
    fake_faces(&mut a);
    for shelf in 0..6 {
        for index in 0..8 {
            a.set_cart_face(shelf, index, TexId::from_raw(79));
        }
    }
    a.set_slot_faces(TexId::from_raw(77), TexId::from_raw(78));
    let shelf = frame(&a);
    assert!(
        drawn(&shelf, 79),
        "the carousel lost its cart before the menu opened"
    );
    let shelf_mouth = strip_y(&a, 78);
    a.apply(Action::QuickMenu);
    let opened = strip_y(&a, 78);
    assert!(
        (opened - shelf_mouth).abs() < 1.0,
        "the carousel menu slid the footer: {shelf_mouth} -> {opened}"
    );
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    let parked = strip_y(&a, 78);
    assert!(
        (parked - (OUT_H as f32 - MOUTH_H)).abs() < 1.0,
        "the empty mouth is not the carousel strip: {parked}"
    );
    let open = frame(&a);
    assert!(
        open.iter()
            .any(|d| matches!(*d, Draw::Part { tex, .. } if tex == TexId::from_raw(77))),
        "the slot back is missing"
    );
    assert!(
        !drawn(&open, 79),
        "a cart is inserted in the footer while no game is playing"
    );
    let (lx, ly, _) = legend_box(&open, 400);
    let (rx, ry, rw) = legend_box(&open, 402);
    let footer = OUT_H as f32 - MOUTH_H;
    assert_eq!((ly, ry), (footer, footer));
    assert!(lx.abs() < 1.0, "Back is not on the left: {lx}");
    let right = rx + rw - HINT_EDGE as f32;
    assert!(
        (right - OUT_W as f32).abs() < 1.0,
        "Open is not on the right: {right}"
    );
    assert!(!drawn(&open, 403), "Resume is on the carousel menu");
    press(&mut a, Btn::Down);
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::EjectSave));
    for _ in 0..30 {
        a.update(1.0 / 60.0);
    }
    let values = frame(&a);
    let (lx, ly, _) = legend_box(&values, 400);
    let (rx, ry, rw) = legend_box(&values, 401);
    let footer = OUT_H as f32 - MOUTH_H;
    assert_eq!((ly, ry), (footer, footer));
    assert!(lx.abs() < 1.0, "Back left the left edge: {lx}");
    let right = rx + rw - HINT_EDGE as f32;
    assert!(
        (right - OUT_W as f32).abs() < 1.0,
        "Change is not on the right: {right}"
    );
    assert!(!drawn(&values, 79), "the value page seated a cart");
}

fn strip_y(a: &App, id: usize) -> f32 {
    frame(a)
        .into_iter()
        .find_map(|d| match d {
            Draw::Part { y, tex, .. } if tex == TexId::from_raw(id) => Some(y),
            _ => None,
        })
        .unwrap_or_else(|| panic!("slot strip {id} is not drawn"))
}

fn legend_box(out: &[Draw], id: usize) -> (f32, f32, f32) {
    placed(out, id)
        .map(|b| (b[0], b[1], b[2]))
        .unwrap_or_else(|| panic!("legend {id} is not drawn"))
}

#[test]
fn the_legend_says_change_on_a_value_row_and_open_on_a_row_that_opens() {
    let (_d, mut a, _) = on_carousel();
    fake_faces(&mut a);
    a.apply(Action::QuickMenu);
    for row in QuickRow::MAIN {
        assert_eq!(a.quick_menu(), Some(row));
        let out = frame(&a);
        assert!(drawn(&out, 400), "no B BACK on {row:?}");
        assert_eq!(drawn(&out, 401), !row.opens(), "CHANGE on {row:?}");
        assert_eq!(drawn(&out, 402), row.opens(), "OPEN on {row:?}");
        press(&mut a, Btn::Down);
    }
}

#[test]
fn the_arrows_stand_only_around_the_selected_rows_value() {
    let (_d, mut a, _) = on_carousel();
    fake_faces(&mut a);
    open_at(&mut a, QuickRow::FastForward);
    let out = frame(&a);
    assert!(
        drawn(&out, 300) && drawn(&out, 301),
        "no arrows on Fast Forward"
    );
    assert!(
        drawn(&out, value(QuickValue::Speed6, true)),
        "6× is not lit"
    );
    assert!(
        drawn(&out, value(QuickValue::Off, false)),
        "sound's OFF is not grey"
    );
    assert!(
        drawn(&out, value(QuickValue::On, false)),
        "rumble's ON is not grey"
    );
    press(&mut a, Btn::B);
    for _ in QuickRow::General.position(&[])..QuickRow::Game.position(&[]) {
        press(&mut a, Btn::Up);
    }
    press(&mut a, Btn::A);
    down_to(&mut a, QuickRow::Wallpaper);
    let out = frame(&a);
    assert!(drawn(&out, 500), "the date and time is not grey");

    down_to(&mut a, QuickRow::DateTime);
    let out = frame(&a);
    assert!(
        !drawn(&out, 300) && !drawn(&out, 301),
        "arrows on a row that opens"
    );
    assert!(drawn(&out, 501), "the date and time in hand is not lit");
}

#[test]
fn the_pointer_stands_left_of_the_selected_row_and_only_it_is_lit() {
    let (_d, mut a, _) = on_carousel();
    fake_faces(&mut a);
    a.apply(Action::QuickMenu);
    for row in QuickRow::MAIN {
        let out = frame(&a);
        let pointers: Vec<_> = out
            .iter()
            .filter(|d| matches!(d, Draw::Tex { tex, .. } if *tex == TexId::from_raw(700)))
            .collect();
        assert_eq!(pointers.len(), 1, "{row:?}: {} pointers", pointers.len());
        let [px, py, pw, ph] = placed(&out, 700).expect("the pointer");
        let [lx, ly, _, lh] = placed(&out, label(row, true)).expect("the lit label");
        assert!(
            px + pw <= lx + MENU_PAD as f32,
            "{row:?}: the pointer runs into its label"
        );
        assert_eq!(
            py + ph / 2.0,
            ly + lh / 2.0,
            "{row:?}: the pointer is off the row"
        );
        let first = row
            .position(&[])
            .saturating_sub(QUICK_ROWS_MAX / 2)
            .min(QuickRow::MAIN.len().saturating_sub(QUICK_ROWS_MAX));
        let visible = &QuickRow::MAIN[first..first + QUICK_ROWS_MAX.min(QuickRow::MAIN.len())];
        for other in QuickRow::MAIN.into_iter().filter(|r| *r != row) {
            if visible.contains(&other) {
                assert!(drawn(&out, label(other, false)), "{other:?} is not grey");
            }
            assert!(!drawn(&out, label(other, true)), "{other:?} is lit");
        }
        press(&mut a, Btn::Down);
    }
}

#[test]
fn labels_leave_room_for_the_pointer_and_values_end_thirty_two_pixels_in() {
    let (_d, mut a, _) = on_carousel();
    fake_faces(&mut a);
    open_at(&mut a, QuickRow::FastForward);
    let out = frame(&a);
    let right = OUT_W as f32 - QUICK_EDGE;
    for row in QuickRow::GAME
        .into_iter()
        .filter(|r| !a.hidden_rows().contains(r))
        .take(QUICK_ROWS_MAX)
    {
        let lit = row == QuickRow::FastForward;
        let [x, ..] = placed(&out, label(row, lit)).expect("a label was not drawn");
        assert_eq!(x + MENU_PAD as f32, QUICK_LABEL_X, "{row:?}'s label");
    }
    let [x, _, w, _] = placed(&out, value(QuickValue::On, false)).expect("rumble's value");
    assert_eq!(x + w - MENU_PAD as f32, right, "an unselected value");
    let [x, _, w, _] = placed(&out, 301).expect("the right arrow");
    assert_eq!(x + w, right, "the arrow around the selected value");
}

#[test]
fn only_the_clock_from_the_menu_offers_b_back() {
    let (_d, mut a, _) = on_carousel();
    fake_faces(&mut a);
    a.set_clock_faces(TexId::from_raw(600), TexId::from_raw(601));
    a.set_clock_back_face((TexId::from_raw(602), 40));
    open_at(&mut a, QuickRow::DateTime);
    press(&mut a, Btn::A);
    let out = frame(&a);
    assert!(drawn(&out, 601), "the clock lost its own key");
    assert!(
        drawn(&out, 602),
        "the clock from the menu does not offer B BACK"
    );

    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let (mut first, _) = app_booting_with_clock(d.path());
    fake_faces(&mut first);
    first.set_clock_faces(TexId::from_raw(600), TexId::from_raw(601));
    first.set_clock_back_face((TexId::from_raw(602), 40));
    let out = frame(&first);
    assert!(drawn(&out, 601), "the first boot clock lost its key");
    assert!(
        !drawn(&out, 602),
        "the first boot clock offers a way back it does not have"
    );
}

#[test]
fn gb_palettes_flips_on_either_arrow_and_saves() {
    let (d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::GbPalettes);
    assert_eq!(a.quick_value(QuickRow::GbPalettes), Some(QuickValue::Off));
    for (btn, want) in [(Btn::Right, true), (Btn::Left, false), (Btn::Left, true)] {
        press(&mut a, btn);
        assert_eq!(
            read_slot_state(d.path()).gb_palettes,
            want,
            "{btn:?} never reached the card"
        );
        assert_eq!(
            a.quick_value(QuickRow::GbPalettes),
            Some(QuickValue::flag(want))
        );
    }
}

#[test]
fn no_row_in_hand_runs_its_arrows_into_its_label() {
    let (_d, mut a) = on_own_wallpaper(slot_store::WallpaperTint::Off);
    let id = TexId::from_raw;
    a.set_quick_menu_faces(QuickMenuFaces {
        labels: QuickRow::ALL
            .iter()
            .enumerate()
            .map(|(i, r)| {
                let w = slot_ui::quick_label_face(*r, true).w;
                [(id(1000 + i), w, 40), (id(2000 + i), w, 40)]
            })
            .collect(),
        pointer: (id(700), 32, 48),
        values: QuickValue::ALL
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let w = slot_ui::value_face(v.text(), true).w;
                [(id(200 + i), w, 40), (id(230 + i), w, 40)]
            })
            .collect(),
        carets: [false, true].map(|right| {
            let f = slot_ui::quick_caret_face(right);
            (id(300 + right as usize), f.w, f.h)
        }),
        legend: [
            (id(400), 70),
            (id(401), 110),
            (id(402), 80),
            (id(403), 90),
            (id(404), 85),
            (id(405), 75),
            (id(406), 75),
        ],
        legend_light: [
            (id(400), 70),
            (id(401), 110),
            (id(402), 80),
            (id(403), 90),
            (id(404), 85),
            (id(405), 75),
            (id(406), 75),
        ],
    });
    for page in [
        &QuickRow::screen_of(Platform::Gba)[..],
        &QuickRow::screen_of(Platform::Gbc)[..],
        &QuickRow::screen_of(Platform::Gb)[..],
        &QuickRow::GAME[..],
        &QuickRow::GENERAL[..],
    ] {
        for &row in page {
            if row.opens() || a.hidden_rows().contains(&row) {
                continue;
            }
            open_at(&mut a, row);
            let out = frame(&a);
            let [lx, _, lw, _] = placed(&out, 2000 + row.index()).expect("the lit label");
            let label_ends = lx + lw - MENU_PAD as f32;
            if let Some([cx, ..]) = placed(&out, 300) {
                assert!(
                    cx - label_ends >= 16.0,
                    "{row:?} in hand puts its arrow {} px from its label",
                    cx - label_ends
                );
            }
            while a.quick_menu().is_some() {
                press(&mut a, Btn::B);
            }
        }
    }
}

#[test]
fn the_about_label_sits_on_the_same_tinted_ground_as_the_menu() {
    let (_d, mut a, _) = on_carousel();
    fake_faces(&mut a);
    a.set_ground(TexId::from_raw(800));
    a.set_blur(TexId::from_raw(801));
    open_at(&mut a, QuickRow::About);
    let menu = frame(&a);
    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::About), "{:?}", a.phase());
    let about = frame(&a);
    assert!(
        matches!(menu[0], Draw::Part { tex, .. } if tex == TexId::from_raw(801)),
        "the menu is not on the blurred wallpaper"
    );
    assert!(
        matches!(menu[1], Draw::Rect { colour, .. } if colour[..3] == [0.0; 3] && colour[3] > 0.5),
        "the menu's wallpaper is not tinted"
    );
    assert_eq!(
        about[..2],
        menu[..2],
        "the About label is not on the menu's tinted ground"
    );
}

fn on_own_wallpaper(tint: slot_store::WallpaperTint) -> (TempDir, App) {
    let (d, _, _) = on_carousel_with(SlotState {
        wallpaper: WallpaperPick::File("bright.png".into()),
        wallpaper_tint: tint,
        ..SlotState::default()
    });
    let dir = d.path().join("Wallpapers");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("bright.png"), b"png").unwrap();
    let (mut a, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_ground(TexId::from_raw(800));
    a.set_wallpaper(TexId::from_raw(802));
    (d, a)
}

fn black_washes(draws: &[Draw]) -> Vec<f32> {
    draws
        .iter()
        .filter_map(|d| match d {
            Draw::Rect { x, y, w, h, colour }
                if *x == 0.0
                    && *y == 0.0
                    && *w == OUT_W as f32
                    && *h == slot_ui::OUT_H as f32
                    && colour[..3] == [0.0; 3] =>
            {
                Some(colour[3])
            }
            _ => None,
        })
        .collect()
}

#[test]
fn wallpaper_tint_hides_until_a_wallpaper_of_your_own_is_picked() {
    let (d, mut a, _) = on_carousel();
    let dir = d.path().join("Wallpapers");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.png"), b"png").unwrap();
    open_at(&mut a, QuickRow::Wallpaper);
    press(&mut a, Btn::Down);
    assert_eq!(
        a.quick_menu(),
        Some(QuickRow::DateTime),
        "the tint row showed on the default wallpaper"
    );
    press(&mut a, Btn::Up);
    for (pick, shown) in [
        (WallpaperPick::Blur, false),
        (WallpaperPick::File("a.png".into()), true),
        (WallpaperPick::None, false),
        (WallpaperPick::Random, true),
        (WallpaperPick::Default, false),
    ] {
        press(&mut a, Btn::Right);
        assert_eq!(a.resolved_wallpaper(), pick);
        press(&mut a, Btn::Down);
        let below = if shown {
            QuickRow::WallpaperTint
        } else {
            QuickRow::DateTime
        };
        assert_eq!(a.quick_menu(), Some(below), "below {pick:?}");
        press(&mut a, Btn::Up);
    }
}

#[test]
fn wallpaper_tint_steps_off_low_medium_high_and_saves() {
    use slot_store::WallpaperTint;
    let (d, mut a) = on_own_wallpaper(WallpaperTint::Off);
    open_at(&mut a, QuickRow::WallpaperTint);
    assert_eq!(
        a.quick_value(QuickRow::WallpaperTint),
        Some(QuickValue::Off)
    );
    for (value, tint) in [
        (QuickValue::Low, WallpaperTint::Low),
        (QuickValue::Medium, WallpaperTint::Medium),
        (QuickValue::High, WallpaperTint::High),
        (QuickValue::Off, WallpaperTint::Off),
    ] {
        press(&mut a, Btn::Right);
        assert_eq!(a.quick_value(QuickRow::WallpaperTint), Some(value));
        assert_eq!(read_slot_state(d.path()).wallpaper_tint, tint);
    }
    press(&mut a, Btn::Left);
    assert_eq!(
        a.quick_value(QuickRow::WallpaperTint),
        Some(QuickValue::High)
    );
}

#[test]
fn the_tint_darkens_your_own_wallpaper_on_the_shelf() {
    use slot_store::WallpaperTint;
    let (_d, a) = on_own_wallpaper(WallpaperTint::Off);
    assert_eq!(black_washes(&frame(&a)), Vec::<f32>::new());
    let mut seen = Vec::new();
    for tint in [
        WallpaperTint::Low,
        WallpaperTint::Medium,
        WallpaperTint::High,
    ] {
        let (_d, a) = on_own_wallpaper(tint);
        let draws = frame(&a);
        let wall = draws
            .iter()
            .position(|d| matches!(d, Draw::Part { tex, .. } if *tex == TexId::from_raw(802)))
            .expect("the wallpaper was not drawn");
        let washes = black_washes(&draws[wall..]);
        assert_eq!(washes.len(), 1, "{tint:?}: {washes:?}");
        seen.push(washes[0]);
    }
    assert!(
        seen.windows(2).all(|w| w[0] < w[1]),
        "each step is not darker than the last: {seen:?}"
    );
}

#[test]
fn the_tint_leaves_the_default_wallpaper_alone() {
    let (_d, mut a, _) = on_carousel_with(SlotState {
        wallpaper_tint: slot_store::WallpaperTint::High,
        ..SlotState::default()
    });
    a.set_ground(TexId::from_raw(800));
    assert_eq!(black_washes(&frame(&a)), Vec::<f32>::new());
}

#[test]
fn a_wide_panel_offers_gb_and_gbc_frames_from_none_through_the_card() {
    let (d, mut a, _) = on_carousel();
    std::fs::write(d.path().join("Bezels/GBC/Pocket.png"), b"png").unwrap();
    std::fs::write(d.path().join("Bezels/GBC/._Pocket.png"), b"no").unwrap();
    assert_eq!(a.resolved_bezel(Platform::Gbc), BezelPick::None);
    open_at(&mut a, QuickRow::BezelOf(Platform::Gbc));
    for want in [
        BezelPick::Default,
        BezelPick::File("Pocket.png".into()),
        BezelPick::None,
    ] {
        press(&mut a, Btn::Right);
        assert_eq!(a.resolved_bezel(Platform::Gbc), want);
    }
    press(&mut a, Btn::Left);
    assert_eq!(
        read_slot_state(d.path()).screen(Platform::Gbc).bezel,
        BezelPick::File("Pocket.png".into())
    );
    assert_eq!(a.resolved_bezel(Platform::Gb), BezelPick::None);
    // The overlay places the game in its own window, so Scale is not offered under it.
    for want in [
        QuickRow::ColourCorrectionOf(Platform::Gbc),
        QuickRow::BlendingOf(Platform::Gbc),
        QuickRow::ShaderOf(Platform::Gbc),
    ] {
        press(&mut a, Btn::Down);
        assert_eq!(a.quick_menu(), Some(want));
    }
    assert!(!a.sp_frame());
}

#[test]
fn the_shader_row_steps_past_the_built_in_shaders_to_the_cards_shader_files() {
    let (d, mut a, _) = on_carousel();
    std::fs::create_dir_all(d.path().join("Shaders")).unwrap();
    std::fs::write(d.path().join("Shaders/crt.glsl"), b"glsl").unwrap();
    std::fs::write(d.path().join("Shaders/notes.txt"), b"no").unwrap();
    assert_eq!(
        a.quick_value(QuickRow::ShaderOf(Platform::Gbc)),
        Some(QuickValue::Simpletex)
    );
    open_at(&mut a, QuickRow::ShaderOf(Platform::Gbc));
    press(&mut a, Btn::Right);
    assert_eq!(a.custom_shader(Platform::Gbc), Some("crt.glsl"));
    assert_eq!(
        read_slot_state(d.path())
            .screen(Platform::Gbc)
            .custom_shader
            .as_deref(),
        Some("crt.glsl")
    );
    press(&mut a, Btn::Right);
    assert_eq!(a.custom_shader(Platform::Gbc), None);
    assert_eq!(
        a.quick_value(QuickRow::ShaderOf(Platform::Gbc)),
        Some(QuickValue::Off)
    );
    press(&mut a, Btn::Left);
    press(&mut a, Btn::Left);
    assert_eq!(a.custom_shader(Platform::Gbc), None);
    assert_eq!(
        a.quick_value(QuickRow::ShaderOf(Platform::Gbc)),
        Some(QuickValue::Simpletex)
    );
    assert_eq!(a.custom_shader(Platform::Gb), None);
}

#[test]
fn a_four_by_three_panel_has_no_ags_102_until_it_is_picked() {
    let (d, mut a, _) = on_carousel();
    a.set_panel((640, 480));
    for platform in [Platform::Gb, Platform::Gbc] {
        assert_eq!(
            a.resolved_bezel(platform),
            BezelPick::Default,
            "{platform:?}"
        );
    }
    // It was every system's frame: a system with no frame of its own now has none.
    for platform in [Platform::Gba, Platform::Nes] {
        assert_eq!(a.resolved_bezel(platform), BezelPick::None, "{platform:?}");
    }
    assert!(!a.sp_frame());
    open_at(&mut a, QuickRow::BezelOf(Platform::Gba));
    // The frame is among what is offered, and picking it turns it on for that game's system only.
    while a.resolved_bezel(Platform::Gba) != BezelPick::Ags102 {
        press(&mut a, Btn::Right);
    }
    assert!(a.sp_frame());
    assert_ne!(a.resolved_bezel(Platform::Gbc), BezelPick::Ags102);
    assert_eq!(
        read_slot_state(d.path()).screen(Platform::Gba).bezel,
        BezelPick::Ags102
    );
    assert_ne!(
        read_slot_state(d.path()).screen(Platform::Gbc).bezel,
        BezelPick::Ags102
    );
}

#[test]
fn a_frame_file_that_is_gone_reads_back_as_none() {
    let mut state = SlotState::default();
    state.screen_mut(Platform::Gb).bezel = BezelPick::File("gone.png".into());
    let (_d, a, _) = on_carousel_with(state);
    assert_eq!(a.resolved_bezel(Platform::Gb), BezelPick::None);
}

#[test]
fn an_overlay_that_places_the_game_itself_has_no_scale_row() {
    let mut state = SlotState::default();
    state.screen_mut(Platform::Gb).bezel = BezelPick::File("Game Boy.png".into());
    let (d, mut a, _) = on_carousel_with(state);
    let overlay = d.path().join("Bezels/GB/Game Boy.png");
    std::fs::create_dir_all(overlay.parent().unwrap()).unwrap();
    std::fs::write(&overlay, b"").unwrap();
    a.set_panel((720, 720));
    assert!(a.scale_choices(Platform::Gb).len() >= 2);
    assert!(a.hidden_rows().contains(&QuickRow::ScaleOf(Platform::Gb)));
    std::fs::remove_file(&overlay).unwrap();
    assert!(!a.hidden_rows().contains(&QuickRow::ScaleOf(Platform::Gb)));
}

#[test]
fn the_clock_turns_to_12_hours_and_back_and_saves() {
    let (d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::Clock);
    assert_eq!(a.quick_value(QuickRow::Clock), Some(QuickValue::Hours24));
    assert!(!a.clock_12h());
    press(&mut a, Btn::Right);
    assert_eq!(a.quick_value(QuickRow::Clock), Some(QuickValue::Hours12));
    assert!(a.clock_12h());
    assert!(
        read_slot_state(d.path()).clock_12h,
        "the 12-hour clock was not saved"
    );
    press(&mut a, Btn::Left);
    assert!(!read_slot_state(d.path()).clock_12h);
}

#[test]
fn hostname_is_visible_without_wifi_and_invalid_done_keeps_the_keyboard() {
    let (_d, mut a, _) = on_carousel();
    assert!(!a.hidden_rows().contains(&QuickRow::Hostname));
    let name = a.hostname_label().to_string();
    open_at(&mut a, QuickRow::Hostname);
    press(&mut a, Btn::A);
    let Phase::Keyboard { keys, .. } = a.phase() else {
        panic!("no keyboard");
    };
    assert_eq!(keys.text(), name);
    press(&mut a, Btn::X);
    press(&mut a, Btn::Start);
    let Phase::Keyboard { keys, .. } = a.phase() else {
        panic!("invalid name closed the keyboard");
    };
    assert_eq!(keys.text(), format!("{name} "));
    assert_eq!(a.hostname_label(), name);
    assert!(
        keys.alert(),
        "invalid hostname did not alert on the keyboard"
    );
    assert_eq!(keys.subtitle(), Some(slot::baseos::HOSTNAME_HINT));
}

#[test]
fn hostname_done_saves_without_changing_the_running_name() {
    let (d, mut a, _) = on_carousel();
    let running = slot::services::hostname();
    open_at(&mut a, QuickRow::Hostname);
    press(&mut a, Btn::A);
    press(&mut a, Btn::Start);
    assert_eq!(a.quick_menu(), Some(QuickRow::Hostname));
    assert_eq!(
        slot::baseos::configured_hostname(d.path()),
        a.hostname_label()
    );
    assert_eq!(slot::services::hostname(), running);
    assert_eq!(
        a.cheevo_text().as_deref(),
        Some("Restart to use the new name")
    );
}

#[test]
fn power_settings_cycle_and_persist_the_literal_values() {
    let (d, mut a, _) = on_carousel();
    open_at(&mut a, QuickRow::SleepAfter);
    for (minutes, text) in [
        (1, "1 min"),
        (3, "3 min"),
        (5, "5 min"),
        (10, "10 min"),
        (0, "Off"),
    ] {
        press(&mut a, Btn::Right);
        assert_eq!(a.quick_value(QuickRow::SleepAfter).unwrap().text(), text);
        assert_eq!(read_slot_state(d.path()).sleep_after, minutes);
    }
    press(&mut a, Btn::Up);
    for (minutes, text) in [
        (5, "5 min"),
        (10, "10 min"),
        (30, "30 min"),
        (0, "Never"),
        (1, "1 min"),
        (3, "3 min"),
    ] {
        press(&mut a, Btn::Right);
        assert_eq!(a.quick_value(QuickRow::PowerOffAfter).unwrap().text(), text);
        assert_eq!(read_slot_state(d.path()).power_off_after, minutes);
    }
}

#[test]
fn a_console_drawn_at_its_own_shape_can_be_stretched_over_the_whole_screen() {
    let d = tmp_root_with_carts(&["Emerald"]);
    std::fs::create_dir_all(d.path().join("Games/NES")).unwrap();
    std::fs::write(d.path().join("Games/NES/Mario.nes"), [0u8; 64]).unwrap();
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_panel((640, 480));
    // It keeps its own shape until asked, in the band, with room for a bezel.
    assert!(!a.game_layout_of(Platform::Nes).panel);
    assert!(!a
        .hidden_rows()
        .contains(&QuickRow::StretchOf(Platform::Nes)));
    open_at(&mut a, QuickRow::StretchOf(Platform::Nes));
    assert_eq!(a.quick_menu(), Some(QuickRow::StretchOf(Platform::Nes)));
    assert_eq!(
        a.quick_value(QuickRow::StretchOf(Platform::Nes)),
        Some(QuickValue::stretch(slot_store::Stretch::Classic))
    );
    press(&mut a, Btn::Right);
    assert_eq!(
        a.quick_value(QuickRow::StretchOf(Platform::Nes)),
        Some(QuickValue::stretch(slot_store::Stretch::FullScreen))
    );
    // Over the whole screen, with no bezel to pick, and kept for that system alone.
    assert!(a.game_layout_of(Platform::Nes).panel);
    assert!(a.hidden_rows().contains(&QuickRow::BezelOf(Platform::Nes)));
    let saved = read_slot_state(d.path());
    assert_eq!(
        saved.stretches[Platform::Nes.index()],
        slot_store::Stretch::FullScreen
    );
    assert_eq!(
        saved.stretches[Platform::Genesis.index()],
        slot_store::Stretch::Classic
    );
}

#[test]
fn the_ds_fills_the_whole_screen_at_its_own_shape() {
    let d = tmp_root_with_carts(&["Emerald"]);
    std::fs::create_dir_all(d.path().join("Games/NDS")).unwrap();
    std::fs::write(d.path().join("Games/NDS/Mario 64 DS.nds"), [0u8; 64]).unwrap();
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.set_panel((720, 720));
    // Over the whole screen, its shape kept, with no bezel round it.
    assert!(a.game_layout_of(Platform::Nds).panel);
    assert!(a.hidden_rows().contains(&QuickRow::BezelOf(Platform::Nds)));
    assert!(!a.game_layout_of(Platform::Nes).panel);
}

#[test]
fn x_on_the_screen_page_hides_and_shows_any_shelf_while_a_opens_its_screen_settings() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    std::fs::create_dir_all(d.path().join("Games/NES")).unwrap();
    std::fs::write(d.path().join("Games/NES/Mario.nes"), [0u8; 64]).unwrap();
    write_slot_state(
        d.path(),
        &SlotState {
            clock_set: true,
            ..SlotState::default()
        },
    )
    .expect("write slot.state");
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert_eq!(a.shelf_platform_name(), Some("Game Boy Advance"));

    // Hide the Apps shelf with X on Settings → Screen → Apps.
    open_at(&mut a, QuickRow::ScreenOf(Platform::Apps));
    assert_eq!(
        a.quick_value(QuickRow::ScreenOf(Platform::Apps)),
        Some(QuickValue::Show)
    );
    // A on Apps does nothing (no screen settings page).
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::ScreenOf(Platform::Apps)));
    // X hides Apps and saves to slot.state.
    press(&mut a, Btn::X);
    assert_eq!(
        a.quick_value(QuickRow::ScreenOf(Platform::Apps)),
        Some(QuickValue::Hide)
    );
    assert!(read_slot_state(d.path()).is_shelf_hidden(Platform::Apps));

    // Return to the shelf and cycle through every visible shelf: Apps must be skipped.
    press(&mut a, Btn::B);
    press(&mut a, Btn::B);
    assert!(matches!(a.phase(), Phase::Shelf));
    let mut seen = Vec::new();
    for _ in 0..4 {
        seen.push(a.shelf_platform_name());
        press(&mut a, Btn::R1);
    }
    assert!(
        !seen.contains(&Some("Apps")),
        "hidden Apps shelf still appeared on R1: {seen:?}"
    );
    assert!(seen.contains(&Some("Game Boy Advance")));
    assert!(seen.contains(&Some("Nintendo Entertainment System")));

    // Hiding the currently active shelf (GBA) moves off it to another visible shelf.
    assert_eq!(a.shelf_platform_name(), Some("Game Boy Advance"));
    open_at(&mut a, QuickRow::ScreenOf(Platform::Gba));
    // A still opens GBA's Screen settings page.
    press(&mut a, Btn::A);
    assert_eq!(
        a.quick_menu(),
        Some(QuickRow::ColourCorrectionOf(Platform::Gba))
    );
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::ScreenOf(Platform::Gba)));
    // X hides GBA.
    press(&mut a, Btn::X);
    assert_eq!(
        a.quick_value(QuickRow::ScreenOf(Platform::Gba)),
        Some(QuickValue::Hide)
    );
    assert!(read_slot_state(d.path()).is_shelf_hidden(Platform::Gba));
    press(&mut a, Btn::B);
    press(&mut a, Btn::B);
    assert_eq!(a.selected_stem(), Some("Mario"));

    // Rebooting keeps GBA and Apps hidden and opens on NES.
    let (mut b, _) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert_eq!(b.selected_stem(), Some("Mario"));
    // Unhiding Apps makes it reachable again.
    open_at(&mut b, QuickRow::ScreenOf(Platform::Apps));
    press(&mut b, Btn::X);
    assert!(!read_slot_state(d.path()).is_shelf_hidden(Platform::Apps));
    press(&mut b, Btn::B);
    press(&mut b, Btn::B);
    press(&mut b, Btn::R1);
    assert_eq!(b.shelf_platform_name(), Some("Apps"));
}
