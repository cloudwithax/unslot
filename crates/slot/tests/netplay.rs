mod common;

use slot::app::{App, GameMenu, LinkRow, Phase};
use slot::cable::Reject;
use slot::emu::{LinkPlay, Speed};
use slot::link_kind::LinkKind;
use slot::session::Session;
use slot_input::{Action, Btn, Millis, RawEvent};
use slot_store::{write_slot_state, Core, Platform, SlotState};
use slot_ui::Toast;
use std::time::{Duration, Instant};

use tempfile::TempDir;

/// A card with one game of one system on it, playing it on `core`.
fn playing(dir: &str, ext: &str, stem: &str, platform: Platform, core: Core) -> (App, TempDir) {
    let d = common::tmp_root_with_carts(&[]);
    let path = d
        .path()
        .join("Games")
        .join(dir)
        .join(format!("{stem}.{ext}"));
    std::fs::create_dir_all(path.parent().expect("a game is in a folder")).expect("create dir");
    std::fs::write(&path, vec![0u8; 0x100]).expect("write rom");

    let mut app = common::app_playing_in(d.path(), stem);
    app.set_platform(platform);
    app.set_core(core);
    app.on_core_ready();
    (app, d)
}

fn a_super_nintendo() -> (App, TempDir) {
    playing("SNES", "sfc", "Zelda", Platform::Snes, Core::Snes9x)
}

/// A Game Boy Advance as `link_ui` seats one: a cart with a retail header, so the link screen
/// has a game it knows.
fn a_game_boy_advance(core: Core) -> (App, TempDir) {
    let d = common::tmp_root_with_carts(&["Emerald"]);
    common::write_retail_header(&d, "Emerald", "POKEMON RUBY", "AXVE");
    let mut app = common::boot(d.path());
    app.apply(Action::Insert);
    app.set_core(core);
    app.set_platform(Platform::Gba);
    app.on_core_ready();
    for _ in 0..120 {
        app.update(1.0 / 60.0);
    }
    (app, d)
}

fn a_game_boy(core: Core, platform: Platform) -> (App, TempDir) {
    let d = common::tmp_root_with_gb_carts(&["Tetris"]);
    let mut app = common::boot(d.path());
    app.apply(Action::Insert);
    app.set_core(core);
    app.set_platform(platform);
    app.on_core_ready();
    for _ in 0..120 {
        app.update(1.0 / 60.0);
    }
    (app, d)
}

#[test]
fn every_system_slot_can_link_is_a_console_with_a_second_controller() {
    let links: Vec<&str> = Platform::ALL
        .into_iter()
        .filter(|p| p.spec().netplay)
        .map(Platform::name)
        .collect();
    assert_eq!(
        links,
        vec![
            "Nintendo Entertainment System",
            "Super Nintendo",
            "Sega Genesis",
            "Sega Master System",
            "PC Engine",
            "Arcade",
            "CPS-1",
            "CPS-2",
            "CPS-3",
            "Neo Geo",
            "Neo Geo CD",
            "Famicom Disk System",
            "Sega 32X",
            "Sega CD",
            "SG-1000",
            "PC Engine CD",
            "SuperGrafx",
            "Atari 2600",
            "Atari 5200",
            "Atari 7800",
            "ColecoVision",
            "Intellivision",
            "Odyssey²",
            "MSX",
        ]
    );
}

#[test]
fn the_handhelds_that_link_inside_their_cores_are_not_stepped_by_slot() {
    // The GBA links through its cores' own wire protocols, and the Game Boy through mGBA's
    // pair of machines, which is the core's business and not this.
    for p in [Platform::Gba, Platform::Gb, Platform::Gbc] {
        assert!(!p.spec().netplay, "{p:?} is run in lockstep as well");
    }
}

#[test]
fn a_system_that_cannot_be_linked_has_no_core_that_could() {
    // Every system slot can step in lockstep runs a core that can, and no others do.
    for p in Platform::ALL {
        if !p.spec().netplay {
            continue;
        }
        assert!(
            p.spec().cores.iter().any(|c| c.netplay()),
            "{p:?} says it can link and has no core for it"
        );
    }
}

#[test]
fn the_systems_one_pad_cannot_drive_are_left_alone() {
    for (p, why) in [
        (Platform::Nintendo64, "drawn with the GPU"),
        (Platform::Dreamcast, "drawn with the GPU"),
        (Platform::Vectrex, "drawn with the GPU"),
        (Platform::VirtualBoy, "one controller"),
        (Platform::GameGear, "one controller"),
        (Platform::PcFx, "one controller"),
        (Platform::WonderSwan, "one controller"),
        (Platform::Lynx, "one controller"),
        (Platform::NeoGeoPocket, "one controller"),
        (Platform::PokemonMini, "one controller"),
        (Platform::Dos, "a keyboard and a mouse"),
        (Platform::Amiga, "a keyboard and a mouse"),
        (Platform::Commodore64, "a keyboard"),
        (Platform::ScummVm, "a mouse"),
    ] {
        assert!(!p.spec().netplay, "{p:?} is {why} and can be linked");
    }
}

#[test]
fn a_system_links_only_on_a_core_that_can_be_stepped() {
    assert!(Platform::Snes.netplay(Core::Snes9x));
    assert!(Platform::Nes.netplay(Core::Fceumm));
    assert!(Platform::Genesis.netplay(Core::GenesisPlusGx));
    assert!(Platform::SegaCd.netplay(Core::Picodrive));
    assert!(Platform::Sega32x.netplay(Core::Picodrive));
    assert!(Platform::NeoGeo.netplay(Core::Fbneo));
    assert!(Platform::ColecoVision.netplay(Core::Gearcoleco));

    // The cores left out: the handheld-built forks of one system's core, the older arcade
    // builds, the computers, the GBA and Game Boy cores, and the ones drawn with the GPU.
    for (p, c) in [
        (Platform::Snes, Core::Snes9x2010),
        (Platform::Snes, Core::MednafenSupafaust),
        (Platform::Nes, Core::Nestopia),
        (Platform::Nes, Core::Quicknes),
        (Platform::Genesis, Core::Clownmdemu),
        (Platform::MasterSystem, Core::Smsplus),
        (Platform::Arcade, Core::Mame2010),
        (Platform::Cps1, Core::Fbalpha2012Cps1),
        (Platform::PlayStation, Core::PcsxRearmed),
        (Platform::PlayStation, Core::Swanstation),
        (Platform::Genesis, Core::Picodrive),
        (Platform::ColecoVision, Core::Bluemsx),
        (Platform::Snes, Core::Mgba),
    ] {
        assert!(!p.netplay(c), "{p:?} links on {}", c.as_str());
    }

    // And the system has to be one that can be linked at all, whatever the core.
    assert!(!Platform::Gba.netplay(Core::Fceumm));
    assert!(!Platform::Pico8.netplay(Core::Fake08));
    assert!(!Platform::Dreamcast.netplay(Core::Flycast));
}

#[test]
fn a_super_nintendo_game_offers_a_session() {
    let (mut app, _d) = a_super_nintendo();
    app.apply(Action::GameMenu);
    assert_eq!(
        app.game_menu(),
        Some(GameMenu::Pick(LinkRow::Host)),
        "a Super Nintendo offered no session"
    );
    assert_eq!(
        app.toast(),
        None,
        "it opened the screen and banished it too"
    );
}

#[test]
fn a_game_boy_inside_its_core_says_there_is_no_link() {
    // mGBA runs a pair of Game Boys inside itself, which the worker is never put into: before
    // this, the menu opened on a session that could not run.
    for core in [Core::Mgba, Core::Gambatte, Core::Gearboy, Core::Tgbdual] {
        for platform in [Platform::Gb, Platform::Gbc] {
            let (mut app, _d) = a_game_boy(core, platform);
            assert!(matches!(app.phase(), Phase::Playing { .. }), "not seated");
            app.apply(Action::GameMenu);
            assert_eq!(app.game_menu(), None, "{core:?} opened a link screen");
            assert_eq!(
                app.toast(),
                Some(Toast::NoLink),
                "{core:?} said nothing about it"
            );
            assert_eq!(app.link_player(), None, "{core:?} set up a link anyway");
        }
    }
}

#[test]
fn a_game_gear_game_says_there_is_no_link() {
    // Game Gear is a single-player handheld whose real multiplayer uses a serial cable, not a
    // second pad port: even on Genesis Plus GX (which supports lockstep for Master System and
    // Genesis), slot must refuse lockstep netplay with NoLink.
    let (mut app, _d) = playing("GG", "gg", "Sonic", Platform::GameGear, Core::GenesisPlusGx);
    assert!(!Platform::GameGear.netplay(Core::GenesisPlusGx));
    app.apply(Action::GameMenu);
    assert_eq!(app.game_menu(), None, "Game Gear opened a link screen");
    assert_eq!(app.toast(), Some(Toast::NoLink), "Game Gear said nothing");
}

#[test]
fn a_system_whose_core_cannot_be_stepped_says_there_is_no_link() {
    for (dir, ext, stem, platform, core) in [
        ("NES", "nes", "Mario", Platform::Nes, Core::Nestopia),
        ("MD", "md", "Sonic", Platform::Genesis, Core::Clownmdemu),
        ("MD", "md", "Sonic", Platform::Genesis, Core::Picodrive),
        (
            "PS",
            "cue",
            "Ridge",
            Platform::PlayStation,
            Core::Swanstation,
        ),
        (
            "PS",
            "cue",
            "Ridge",
            Platform::PlayStation,
            Core::PcsxRearmed,
        ),
        ("SNES", "sfc", "Zelda", Platform::Snes, Core::Mgba),
    ] {
        let (mut app, _d) = playing(dir, ext, stem, platform, core);
        app.apply(Action::GameMenu);
        assert_eq!(app.game_menu(), None, "{platform:?} opened a link screen");
        assert_eq!(
            app.toast(),
            Some(Toast::NoLink),
            "{platform:?} said nothing"
        );
    }
}

#[test]
fn every_system_that_can_link_opens_the_screen_on_a_core_that_can() {
    // One game of every system it offers a session for, on the first core that can be stepped.
    for p in Platform::ALL.into_iter().filter(|p| p.spec().netplay) {
        let Some(core) = p.spec().cores.iter().copied().find(|c| c.netplay()) else {
            continue;
        };
        let d = common::tmp_root_with_carts(&[]);
        let path = d
            .path()
            .join("Games")
            .join(p.dir_name())
            .join(format!("a_game.{}", p.extensions()[0]));
        std::fs::create_dir_all(path.parent().expect("a game is in a folder")).expect("create dir");
        std::fs::write(&path, vec![0u8; 0x100]).expect("write rom");
        // A system whose core will not start without a BIOS gets an empty file where it looks,
        // as the card is what a game is seated by.
        for entry in p.spec().bios {
            let name = entry.split('|').next().expect("one name at least");
            let at = match name.strip_prefix('@') {
                Some(name) => d.path().join("Games").join(p.dir_name()).join(name),
                None => d.path().join("BIOS").join(name),
            };
            std::fs::create_dir_all(at.parent().expect("a file is in a folder"))
                .expect("create dir");
            std::fs::write(&at, [0u8; 4]).expect("write bios");
        }
        let mut app = common::app_playing_in(d.path(), "a_game");
        app.set_platform(p);
        app.set_core(core);
        app.on_core_ready();
        app.apply(Action::GameMenu);
        assert_eq!(
            app.game_menu(),
            Some(GameMenu::Pick(LinkRow::Host)),
            "{p:?} on {} offered no session",
            core.as_str()
        );
    }
}

#[test]
fn the_link_screen_shows_the_wireless_way_for_a_system_with_no_port() {
    let (mut app, _d) = a_super_nintendo();
    app.apply(Action::GameMenu);
    assert_eq!(
        app.link_hardware(),
        LinkKind::Wireless,
        "a Super Nintendo was shown a link cable"
    );
    // There is no second way for it to link, so Select has nothing to switch to.
    app.apply(Action::GbaDown(Btn::Select));
    assert_eq!(app.link_hardware(), LinkKind::Wireless);
}

#[test]
fn a_game_boy_advance_game_offers_its_own_link_as_it_did() {
    let (mut app, _d) = a_game_boy_advance(Core::Mgba);
    app.apply(Action::GameMenu);
    assert_eq!(app.game_menu(), Some(GameMenu::Pick(LinkRow::Host)));
    assert_eq!(app.link_hardware(), LinkKind::Cable);
}

#[test]
fn a_netplay_session_runs_the_host_on_port_0_and_the_joiner_on_port_1() {
    let (mut app, _d) = a_super_nintendo();
    app.begin_link(0);
    assert_eq!(app.link_play(0), LinkPlay::Lockstep { player: 0 });
    app.end_link();
    app.begin_link(1);
    assert_eq!(app.link_play(1), LinkPlay::Lockstep { player: 1 });
}

#[test]
fn a_game_boy_advance_session_is_its_cores_own_link() {
    let (mut app, _d) = a_game_boy_advance(Core::Gpsp);
    app.begin_link(1);
    assert_eq!(app.link_play(1), LinkPlay::CoreLink);
}

#[test]
fn mgbas_pair_of_machines_is_not_a_lockstep_session() {
    // Picking the host under mGBA sets the pair's player and loads the core for it, and the
    // session that follows is the core's own pair rather than two copies of it.
    let (mut app, _d) = a_game_boy_advance(Core::Mgba);
    app.apply(Action::GameMenu);
    app.apply(Action::GbaDown(Btn::A));
    assert_eq!(app.link_player(), Some(0));
    assert!(
        matches!(app.game_menu(), Some(GameMenu::Working { .. })),
        "mGBA did not go on to load the core for its pair"
    );
    assert_eq!(app.link_play(0), LinkPlay::Paired { player: 0 });
}

#[test]
fn a_started_session_runs_the_core_the_game_is_already_on() {
    let _port = common::link_port_lock();
    let (mut app, _d) = a_super_nintendo();
    app.apply(Action::GameMenu);
    app.apply(Action::GbaDown(Btn::A));
    assert_eq!(
        app.link_player(),
        None,
        "it set the core up for a pair of machines"
    );
    assert_eq!(
        app.take_link_reload(),
        None,
        "it loaded a core that was already running the game"
    );
    assert!(
        matches!(app.game_menu(), Some(GameMenu::Working { .. })),
        "the session never started: {:?}",
        app.game_menu()
    );
    app.apply(Action::GbaDown(Btn::B));
}

#[test]
fn a_refused_netplay_session_says_why_and_unplugs() {
    for (fail, want) in [
        (Reject::Protocol, Toast::SlotMismatch),
        (Reject::Core, Toast::CoreMismatch),
        (Reject::Rom, Toast::GameMismatch),
        (Reject::State, Toast::GameRefused),
        (Reject::Drift, Toast::LinkDrifted),
    ] {
        let (mut app, _d) = a_super_nintendo();
        app.begin_link(1);
        app.netplay_refused(fail);
        assert!(!app.link_active(), "{fail:?} left the session running");
        assert_eq!(app.toast(), Some(want), "{fail:?} said the wrong thing");
        assert!(
            matches!(app.game_menu(), Some(GameMenu::Unplug { .. })),
            "{fail:?} did not unplug the seat"
        );
    }
}

#[test]
fn a_refusal_with_no_session_says_nothing() {
    let (mut app, _d) = a_super_nintendo();
    app.netplay_refused(Reject::Core);
    assert_eq!(app.toast(), None);
    assert_eq!(app.game_menu(), None);
}

/// A session over a Super Nintendo game, on the core it would be seated on.
fn snes_session() -> (Session, TempDir, Millis) {
    let d = common::tmp_root_with_carts(&[]);
    let path = d.path().join("Games/SNES/Zelda.sfc");
    std::fs::create_dir_all(path.parent().expect("a game is in a folder")).expect("create dir");
    std::fs::write(&path, vec![0u8; 0x100]).expect("write rom");
    slot_store::write_selected_core(d.path(), "Zelda", Core::Snes9x).expect("write core");
    write_slot_state(
        d.path(),
        &SlotState {
            cart: Some("Zelda".into()),
            clock_set: true,
            utc_offset_min: 0,
            ..Default::default()
        },
    )
    .expect("write slot.state");

    let mut s = Session::boot(d.path().to_path_buf());
    let mut now: Millis = 0;
    let deadline = Instant::now() + Duration::from_secs(10);
    while !matches!(s.app().phase(), Phase::Playing { .. }) {
        assert!(Instant::now() < deadline, "the cart never seated");
        step(&mut s, &mut now, &[]);
        std::thread::sleep(Duration::from_millis(1));
    }
    (s, d, now)
}

fn step(s: &mut Session, now: &mut Millis, events: &[RawEvent]) {
    *now += 16;
    s.feed(events.iter().copied(), *now);
    s.update(1.0 / 60.0);
}

#[test]
fn the_menu_over_a_session_does_not_pause_the_game() {
    // Both devices step the same frames: this end pausing to look at a menu would stall the
    // other until the session timed out, so a session is the one thing a menu never pauses.
    let (mut s, _d, mut now) = snes_session();
    let deadline = Instant::now() + Duration::from_secs(10);
    while s.observed_speed() != Some(Speed::Normal) {
        assert!(Instant::now() < deadline, "the game never started running");
        step(&mut s, &mut now, &[]);
        std::thread::sleep(Duration::from_millis(1));
    }
    s.app_mut().begin_link(0);
    step(
        &mut s,
        &mut now,
        &[RawEvent::Down(Btn::Select), RawEvent::Down(Btn::Menu)],
    );
    assert!(
        matches!(s.app().game_menu(), Some(GameMenu::Linked { .. })),
        "the link overlay never opened: {:?}",
        s.app().game_menu()
    );
    let deadline = Instant::now() + Duration::from_secs(10);
    while Instant::now() < deadline {
        assert_ne!(
            s.observed_speed(),
            Some(Speed::Paused),
            "the menu paused one end of a session"
        );
        step(&mut s, &mut now, &[]);
    }
}
