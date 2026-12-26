//! The Network pages driven against the pretend radio every build off the device uses.

mod common;

use std::time::{Duration, Instant};

use common::{app_booting_at, app_playing_with_state, tmp_root_with_carts, CLOCK_IS_SET};
use slot::app::{App, PageModel, Phase};
use slot::wifi::SimWifi;
use slot_input::{Action, Btn};
use slot_store::{read_slot_state, write_slot_state, Platform, SlotState};
use slot_ui::{ButtonLegend, ListPage, QuickRow};

fn press(a: &mut App, btn: Btn) {
    a.apply(Action::GbaDown(btn));
    a.apply(Action::GbaUp(btn));
}

/// Ticks the app until `done` holds, so the radio's thread has had its say.
fn until(a: &mut App, done: impl Fn(&App) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut now = 0;
    while !done(a) && Instant::now() < deadline {
        now += 16;
        a.tick_ms(now);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(done(a), "it never settled: {:?}", a.phase());
}

fn list(a: &App) -> ListPage {
    match a.page_model() {
        Some(PageModel::List(list)) => list,
        other => panic!("not on the network list: {other:?}"),
    }
}

/// What A says it does on the row the cursor is on, if anything.
fn action(a: &App) -> Option<String> {
    list(a)
        .legends
        .into_iter()
        .find(|l| l.buttons == [ButtonLegend::A])
        .map(|l| l.label)
}

/// Opens the settings, turns the Wi-Fi on and opens the network list.
fn on_network_list() -> (tempfile::TempDir, App) {
    // Two games, or slot goes straight into the one there is.
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let set = SlotState {
        clock_set: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &set).expect("write slot.state");
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::MAIN.len() {
        if a.quick_menu() == Some(QuickRow::Network) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(
        a.quick_menu(),
        Some(QuickRow::Network),
        "no Network row in the menu"
    );
    press(&mut a, Btn::A);
    assert_eq!(a.quick_menu(), Some(QuickRow::Bluetooth));
    press(&mut a, Btn::Down);
    assert_eq!(a.quick_menu(), Some(QuickRow::Wifi));
    assert!(
        a.hidden_rows().contains(&QuickRow::WifiNetworks),
        "the network list was offered with the Wi-Fi off"
    );
    press(&mut a, Btn::Right);
    assert!(
        read_slot_state(d.path()).wifi,
        "turning the Wi-Fi on was not saved"
    );
    press(&mut a, Btn::Down);
    assert_eq!(a.quick_menu(), Some(QuickRow::WifiNetworks));
    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::Networks { .. }));
    until(&mut a, |a| {
        list(a).rows.len() > 1 && !a.wifi_view().networks.is_empty()
    });
    (d, a)
}

fn row_of(a: &App, ssid: &str) -> usize {
    list(a)
        .rows
        .iter()
        .position(|r| r.label == ssid)
        .unwrap_or_else(|| panic!("{ssid} is not listed"))
}

fn go_to_row(a: &mut App, at: usize) {
    for _ in 0..at {
        press(a, Btn::Down);
    }
    assert_eq!(list(a).cursor, at);
}

#[test]
fn the_list_shows_every_network_in_range_and_a_way_to_a_hidden_one() {
    let (_d, a) = on_network_list();
    let page = list(&a);
    let labels: Vec<&str> = page.rows.iter().map(|r| r.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Home-5G",
            "Cafe Guest",
            "Office-EAP",
            "Neighbour",
            "Other network..."
        ]
    );
    assert_eq!(page.rows[0].bars, Some(3));
    assert_eq!(page.rows[1].detail, "Open");
    assert_eq!(page.rows[2].detail, "Not supported");
}

#[test]
fn an_open_network_joins_with_one_press() {
    let (_d, mut a) = on_network_list();
    let at = row_of(&a, "Cafe Guest");
    go_to_row(&mut a, at);
    press(&mut a, Btn::A);
    until(&mut a, |a| a.wifi_view().connected.is_some());
    let page = list(&a);
    assert!(
        page.status.contains("Connected to Cafe Guest"),
        "{}",
        page.status
    );
    assert_eq!(page.rows[row_of(&a, "Cafe Guest")].detail, "Connected");
}

#[test]
fn a_secured_network_asks_for_its_password_and_says_when_it_is_wrong() {
    let (_d, mut a) = on_network_list();
    press(&mut a, Btn::A);
    let Some(keys) = a.keyboard() else {
        panic!("Home-5G did not ask for a password: {:?}", a.phase());
    };
    assert_eq!(keys.text(), "", "the field did not start empty");
    for _ in 0..5 {
        press(&mut a, Btn::A);
    }
    press(&mut a, Btn::Start);
    assert!(
        a.keyboard().is_some_and(|k| k.alert()),
        "a 5-letter WPA password did not refuse inline"
    );
    for _ in 0..3 {
        press(&mut a, Btn::A);
    }
    press(&mut a, Btn::Start);
    assert!(
        matches!(a.phase(), Phase::Networks { .. }),
        "Start did not send it"
    );
    until(&mut a, |a| a.wifi_view().error.is_some());
    assert_eq!(list(&a).status, "Wrong password");
    assert!(a.wifi_view().connected.is_none());
}

#[test]
fn the_keyboard_gives_up_on_menu_and_keeps_the_place_in_the_list() {
    let (_d, mut a) = on_network_list();
    let at = row_of(&a, "Neighbour");
    go_to_row(&mut a, at);
    press(&mut a, Btn::A);
    assert!(matches!(a.phase(), Phase::Keyboard { .. }));
    press(&mut a, Btn::B);
    assert!(
        matches!(a.phase(), Phase::Keyboard { .. }),
        "B threw the password away"
    );
    a.apply(Action::QuickMenu);
    assert!(
        a.keyboard().is_some_and(|k| k.help()),
        "Menu did not open Keyboard Help"
    );
    press(&mut a, Btn::B);
    assert!(
        a.keyboard().is_some_and(|k| !k.help()),
        "B did not close Keyboard Help"
    );
    press(&mut a, Btn::Y);
    assert!(matches!(a.phase(), Phase::Networks { cursor, .. } if *cursor == at));
}

#[test]
fn a_hidden_network_is_asked_for_by_name_then_password() {
    let (_d, mut a) = on_network_list();
    let at = list(&a).rows.len() - 1;
    go_to_row(&mut a, at);
    press(&mut a, Btn::A);
    let Some(keys) = a.keyboard() else {
        panic!("no keyboard for the name");
    };
    assert_eq!(keys.text(), "");
    press(&mut a, Btn::A);
    press(&mut a, Btn::Start);
    assert!(
        matches!(a.phase(), Phase::Keyboard { .. }),
        "the password was not asked for after the name"
    );
}

#[test]
fn an_unsupported_network_says_why_and_stays_put() {
    let (_d, mut a) = on_network_list();
    let at = row_of(&a, "Office-EAP");
    go_to_row(&mut a, at);
    press(&mut a, Btn::A);
    assert!(
        list(&a).status.contains("not supported"),
        "{}",
        list(&a).status
    );
}

#[test]
fn b_goes_back_to_the_network_settings() {
    let (_d, mut a) = on_network_list();
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::WifiNetworks));
}

#[test]
fn the_pretend_radio_takes_the_password_it_says_it_does() {
    assert_eq!(
        SimWifi::PASSWORD.len(),
        8,
        "the sim password is no valid WPA length"
    );
}

/// Opens the settings' Network page, turns Bluetooth on and opens its device list.
fn on_device_list() -> (tempfile::TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let set = SlotState {
        clock_set: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &set).expect("write slot.state");
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::MAIN.len() {
        if a.quick_menu() == Some(QuickRow::Network) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    for _ in 0..QuickRow::NETWORK.len() {
        if a.quick_menu() == Some(QuickRow::Bluetooth) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(
        a.quick_menu(),
        Some(QuickRow::Bluetooth),
        "no Bluetooth row"
    );
    assert!(a.hidden_rows().contains(&QuickRow::BtDevices));
    press(&mut a, Btn::Right);
    assert!(
        read_slot_state(d.path()).bluetooth,
        "turning Bluetooth on was not saved"
    );
    for _ in 0..QuickRow::NETWORK.len() {
        if a.quick_menu() == Some(QuickRow::BtDevices) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    assert!(
        matches!(a.phase(), Phase::Devices { .. }),
        "{:?}",
        a.phase()
    );
    until(&mut a, |a| a.bt_view().devices.len() == 4);
    (d, a)
}

#[test]
fn bluetooth_searches_when_nothing_is_paired_and_pairs_headphones_with_a() {
    let (_d, mut a) = on_device_list();
    let at = list(&a)
        .rows
        .iter()
        .position(|r| r.label == "WH-1000XM4")
        .expect("the headphones were not found");
    assert_eq!(list(&a).rows[at].detail, "Headphones");
    go_to_row(&mut a, at);
    press(&mut a, Btn::A);
    until(&mut a, |a| a.bt_view().audio().is_some());
    let page = list(&a);
    assert_eq!(
        page.rows[0].label, "WH-1000XM4",
        "the paired device is not first"
    );
    assert_eq!(page.rows[0].detail, "Connected");
    assert_eq!(page.status, "1 device connected");
}

#[test]
fn a_device_that_will_not_pair_says_so() {
    let (_d, mut a) = on_device_list();
    let at = list(&a)
        .rows
        .iter()
        .position(|r| r.label == "Stubborn")
        .expect("listed");
    go_to_row(&mut a, at);
    press(&mut a, Btn::A);
    until(&mut a, |a| a.bt_view().error.is_some());
    assert_eq!(list(&a).status, "Could not connect to Stubborn");
}

#[test]
fn a_bluetooth_le_controller_that_never_bonds_says_so_instead_of_connected() {
    let (_d, mut a) = on_device_list();
    let at = list(&a)
        .rows
        .iter()
        .position(|r| r.label == "Xbox Wireless Controller")
        .expect("listed");
    go_to_row(&mut a, at);
    press(&mut a, Btn::A);
    until(&mut a, |a| a.bt_view().error.is_some());
    let page = list(&a);
    assert_eq!(
        page.status,
        "Xbox Wireless Controller would not pair. Turn Bluetooth off and on, then try again"
    );
    assert!(page.rows.iter().all(|r| r.detail != "Connected"));
}

#[test]
fn x_forgets_a_paired_device() {
    let (_d, mut a) = on_device_list();
    press(&mut a, Btn::A);
    until(&mut a, |a| a.bt_view().devices.iter().any(|d| d.paired));
    press(&mut a, Btn::X);
    until(&mut a, |a| !a.bt_view().devices.iter().any(|d| d.paired));
}

/// Opens the services page under Network.
fn on_services(d: &tempfile::TempDir) -> App {
    let set = SlotState {
        clock_set: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &set).expect("write slot.state");
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::MAIN.len() {
        if a.quick_menu() == Some(QuickRow::Network) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    for _ in 0..QuickRow::NETWORK.len() {
        if a.quick_menu() == Some(QuickRow::Services) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::Services), "no Services row");
    press(&mut a, Btn::A);
    assert!(
        matches!(a.phase(), Phase::Services { .. }),
        "{:?}",
        a.phase()
    );
    a
}

fn detail(a: &App, label: &str) -> String {
    list(a)
        .rows
        .iter()
        .find(|r| r.label == label)
        .unwrap_or_else(|| panic!("no {label} row"))
        .detail
        .clone()
}

fn go_to(a: &mut App, label: &str) {
    let at = row_of(a, label);
    go_to_row(a, at);
}

#[test]
fn ssh_starts_on_and_turning_it_off_is_kept() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = on_services(&d);
    assert_eq!(detail(&a, "SSH"), "On");
    assert_eq!(detail(&a, "Password"), "BaseOS's");
    press(&mut a, Btn::A);
    assert_eq!(detail(&a, "SSH"), "Off");
    assert!(
        !read_slot_state(d.path()).ssh,
        "turning SSH off was not saved"
    );
}

#[test]
fn file_sharing_asks_for_a_password_first_then_shares() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = on_services(&d);
    go_to(&mut a, "File sharing");
    press(&mut a, Btn::A);
    assert!(
        a.keyboard().is_some(),
        "sharing began with no password: {:?}",
        a.phase()
    );
    for _ in 0..4 {
        press(&mut a, Btn::A);
    }
    press(&mut a, Btn::Start);
    assert!(
        matches!(a.phase(), Phase::Services { .. }),
        "{:?}",
        a.phase()
    );
    let saved = read_slot_state(d.path());
    assert!(saved.samba, "sharing did not come on after the password");
    assert_eq!(saved.password.map(|p| p.len()), Some(4));
    assert_eq!(detail(&a, "File sharing"), "On");
    assert_eq!(detail(&a, "Password"), "Set");
}

#[test]
fn syncthing_asks_for_a_password_then_x_shows_its_device_id() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = on_services(&d);
    go_to(&mut a, "Syncthing");
    press(&mut a, Btn::A);
    assert!(
        a.keyboard().is_some(),
        "Syncthing began with no password: {:?}",
        a.phase()
    );
    for _ in 0..4 {
        press(&mut a, Btn::A);
    }
    press(&mut a, Btn::Start);
    let saved = read_slot_state(d.path());
    assert!(
        saved.syncthing,
        "Syncthing did not come on after the password"
    );
    assert!(!saved.samba, "the password turned file sharing on too");
    assert_eq!(detail(&a, "Syncthing"), "On");
    until(&mut a, |a| a.services_view().syncthing_id.is_some());
    press(&mut a, Btn::X);
    let Some(PageModel::Qr(qr)) = a.page_model() else {
        panic!("no device ID to scan: {:?}", a.phase());
    };
    assert_eq!(qr.url, slot::services::SimServices::SYNCTHING_ID);
    press(&mut a, Btn::B);
    assert!(matches!(a.phase(), Phase::Services { .. }));
    assert_eq!(action(&a), Some("Turn Off".to_string()));
}

#[test]
fn syncthing_coming_on_turns_romms_save_sync_off() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let conf = slot::romm::Conf {
        server: "http://romm".into(),
        token: "rmm_sim".into(),
        device: slot::romm::SimRomm::DEVICE.into(),
        saves: true,
        ..slot::romm::Conf::default()
    };
    slot::romm::write(d.path(), &conf).unwrap();
    let mut a = on_services(&d);
    go_to(&mut a, "Syncthing");
    press(&mut a, Btn::A);
    for _ in 0..4 {
        press(&mut a, Btn::A);
    }
    press(&mut a, Btn::Start);
    assert!(read_slot_state(d.path()).syncthing);
    assert!(!slot::romm::read(d.path()).saves);
    assert_eq!(
        list(&a).status,
        "RomM's save sync is off now: it and Syncthing would both change saves"
    );
}

#[test]
fn tailscale_shows_a_code_to_sign_in_and_x_turns_it_off() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = on_services(&d);
    go_to(&mut a, "Tailscale");
    press(&mut a, Btn::A);
    until(&mut a, |a| detail(a, "Tailscale") == "Sign in");
    assert_eq!(action(&a), Some("Sign In".to_string()));
    press(&mut a, Btn::A);
    let Some(PageModel::Qr(qr)) = a.page_model() else {
        panic!("no code to scan: {:?}", a.phase());
    };
    assert_eq!(qr.url, slot::services::SimServices::URL);
    press(&mut a, Btn::X);
    assert!(matches!(a.phase(), Phase::Services { .. }));
    assert!(!read_slot_state(d.path()).tailscale);
    until(&mut a, |a| detail(a, "Tailscale") == "Off");
}

#[test]
fn the_vpn_steps_through_the_cards_tunnels_and_back_to_off() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let mut a = on_services(&d);
    go_to(&mut a, "VPN");
    press(&mut a, Btn::A);
    assert_eq!(
        list(&a).status,
        "Put WireGuard configs in Config/wireguard on the card"
    );
    let dir = d.path().join(slot::wireguard::WG_DIR);
    std::fs::create_dir_all(&dir).unwrap();
    let conf = "[Interface]\nPrivateKey = yAnz5TF+lXXJte14tji3zlMNq+hd2rYUIgJBgB3fBmk=\nAddress = 10.0.0.2/32\n[Peer]\nPublicKey = xTIBA5rboUvnH4htodjb6e697QjLERt1NAB4mZqp8Dg=\nAllowedIPs = 10.0.0.0/24\n";
    for name in ["home", "work"] {
        std::fs::write(dir.join(format!("{name}.conf")), conf).unwrap();
    }
    press(&mut a, Btn::A);
    until(&mut a, |a| detail(a, "VPN") == "home");
    press(&mut a, Btn::A);
    until(&mut a, |a| detail(a, "VPN") == "work");
    assert_eq!(read_slot_state(d.path()).vpn.as_deref(), Some("work"));
    press(&mut a, Btn::A);
    assert_eq!(detail(&a, "VPN"), "Off");
    assert_eq!(read_slot_state(d.path()).vpn, None);
}

/// Opens the updates page under Network, which looks for releases as it opens.
fn on_updates(d: &tempfile::TempDir) -> App {
    let set = SlotState {
        clock_set: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &set).expect("write slot.state");
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::MAIN.len() {
        if a.quick_menu() == Some(QuickRow::Online) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    for _ in 0..QuickRow::ONLINE.len() {
        if a.quick_menu() == Some(QuickRow::Updates) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::Updates), "no Updates row");
    press(&mut a, Btn::A);
    assert!(
        matches!(a.phase(), Phase::Updates { .. }),
        "{:?}",
        a.phase()
    );
    a
}

#[test]
fn updates_offer_the_newer_releases_and_a_downloaded_one_restarts_to_install() {
    use slot::update::SimUpdates;
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    std::fs::write(d.path().join("System/version"), "v2.0.0\n").unwrap();
    let mut a = on_updates(&d);
    let get = |v: &str| format!("{v} available");
    until(&mut a, |a| {
        detail(a, "unslot") == get(SimUpdates::UNSLOT)
            && detail(a, "BaseOS") == get(SimUpdates::BASEOS)
    });
    assert_eq!(list(&a).status, "unslot v2.0.0   BaseOS 1.4.0");
    assert_eq!(action(&a), Some(format!("Download {}", SimUpdates::UNSLOT)));
    press(&mut a, Btn::A);
    until(&mut a, |a| detail(a, "unslot") == "Ready to install");
    assert!(
        d.path()
            .join(slot::pak::file_name(SimUpdates::UNSLOT))
            .exists(),
        "the signed pack is not at the card's root"
    );
    assert_eq!(
        list(&a).status,
        "Installs when the device restarts. Keep the power connected"
    );
    assert_eq!(action(&a), Some("Restart to Install".to_string()));
    press(&mut a, Btn::A);
    assert!(a.restarting(), "A on a downloaded update did not restart");
}

fn type_server(a: &mut App, name: &str) {
    press(a, Btn::A);
    for ch in name.chars() {
        // The slash is on Shift.
        if ch == '/' {
            press(a, Btn::Select);
        }
        let keys = a.keyboard().expect("no keyboard");
        let (r, c) = (0..keys.rows().len())
            .find_map(|r| {
                let at = |cap: &_| keys.label(*cap) == ch.to_string();
                keys.rows()[r].iter().position(at).map(|c| (r, c))
            })
            .unwrap_or_else(|| panic!("no {ch:?} key"));
        while a.keyboard().unwrap().row() != r {
            press(a, Btn::Down);
        }
        while a.keyboard().unwrap().col() != c {
            press(a, Btn::Right);
        }
        press(a, Btn::A);
        if ch == '/' {
            press(a, Btn::Select);
        }
    }
    press(a, Btn::Start);
}

/// The page's text while it asks about the server.
fn asked(a: &App) -> Option<String> {
    match a.page_model() {
        Some(PageModel::Text(p)) => {
            assert!(
                p.lines.len() <= slot_ui::TEXT_LINES,
                "the warning is cut short"
            );
            Some(format!("{} {}", p.title, p.lines.join(" ")))
        }
        _ => None,
    }
}

#[test]
fn a_custom_server_is_warned_of_then_used_and_official_updates_can_be_restored() {
    use slot::update::{SimUpdates, Stage};
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let version = d.path().join("System/version");
    std::fs::write(&version, "v2.17.0\n").unwrap();
    let mut a = on_updates(&d);
    until(&mut a, |a| detail(a, "unslot") == "Up to date");
    press(&mut a, Btn::Up);
    assert_eq!(detail(&a, "Update Server"), "Official");
    // Once BaseOS has been looked for as well.
    until(&mut a, |a| {
        action(a) == Some("Use a Custom Server".to_string())
    });

    // One with no releases is denied, and nothing changes.
    type_server(&mut a, "dev/empty");
    until(&mut a, |a| list(a).status.contains("no release yet"));
    assert_eq!(detail(&a, "Update Server"), "Official");

    // Backing out of the warning changes nothing either, and A does not agree to it.
    type_server(&mut a, "dev/unslot");
    until(&mut a, |a| asked(a).is_some());
    let warning = asked(&a).unwrap();
    assert!(warning.contains("dev/unslot has unslot v2.18.0-dev.1"));
    assert!(warning.contains("could break"), "{warning}");
    press(&mut a, Btn::A);
    a.update(0.05);
    assert!(asked(&a).is_some(), "A agreed to the server");
    press(&mut a, Btn::B);
    until(&mut a, |a| asked(a).is_none());
    assert_eq!(detail(&a, "Update Server"), "Official");

    type_server(&mut a, "dev/unslot");
    until(&mut a, |a| asked(a).is_some());
    press(&mut a, Btn::X);
    let custom = format!("{} available", SimUpdates::CUSTOM);
    until(&mut a, |a| {
        asked(a).is_none()
            && detail(a, "Update Server") == "Custom"
            && detail(a, "unslot") == custom
    });
    assert_eq!(list(&a).status, "unslot updates come from dev/unslot");
    until(&mut a, |a| {
        a.updates_view().baseos.as_ref().map(|t| &t.stage)
            == Some(&Stage::Available(SimUpdates::BASEOS.into()))
    });
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    until(&mut a, |a| detail(a, "unslot") == "Ready to install");
    let pak = d.path().join(slot::pak::file_name(SimUpdates::CUSTOM));
    assert!(pak.exists());

    // The launcher has slot unpack it, and moves what that leaves into the new System.
    let key = slot::pak::build::test_key();
    let zip = d.path().join("out.zip");
    slot::update::unpack(&pak, &zip, &key).expect("the approved pack was refused");
    let from = d.path().join(".unslot-update/from-server");
    assert_eq!(
        std::fs::read_to_string(&from).unwrap(),
        "https://github.com/dev/unslot\n"
    );
    std::fs::rename(from, d.path().join("System/from-server")).unwrap();
    std::fs::write(&version, "v2.18.0-dev.1\n").unwrap();
    drop(a);
    // Or the first start of the new version opens on them.
    std::fs::remove_file(d.path().join(slot::release_notes::NOTES_FILE)).unwrap();

    let mut a = on_updates(&d);
    until(&mut a, |a| detail(a, "unslot") == "Ready to install");
    press(&mut a, Btn::Up);
    until(&mut a, |a| {
        action(a) == Some("Restore Official".to_string())
    });
    press(&mut a, Btn::A);
    until(&mut a, |a| asked(a).is_some());
    assert!(asked(&a).unwrap().contains("could break"));
    press(&mut a, Btn::X);
    let official = format!("{} available", SimUpdates::UNSLOT);
    until(&mut a, |a| {
        asked(a).is_none()
            && detail(a, "Update Server") == "Official"
            && detail(a, "unslot") == official
    });
    assert!(!pak.exists(), "the custom pack was left to install");
    press(&mut a, Btn::Down);
    assert_eq!(
        action(&a),
        Some(format!("Go Back to {}", SimUpdates::UNSLOT))
    );
    press(&mut a, Btn::A);
    until(&mut a, |a| detail(a, "unslot") == "Ready to install");
    let pak = d.path().join(slot::pak::file_name(SimUpdates::UNSLOT));
    slot::update::unpack(&pak, &zip, &key).unwrap();
    assert!(!d.path().join(".unslot-update/from-server").exists());
}

#[test]
fn game_art_labels_what_it_finds_and_shows_it_without_a_restart() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    // Eight zero bytes: the game the pretend database knows by its CRC.
    std::fs::write(d.path().join("Games/GBA/Zero.gba"), [0u8; 8]).unwrap();
    let set = SlotState {
        clock_set: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &set).expect("write slot.state");
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::MAIN.len() {
        if a.quick_menu() == Some(QuickRow::Online) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    for _ in 0..QuickRow::ONLINE.len() {
        if a.quick_menu() == Some(QuickRow::GameArt) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::GameArt), "no Game Art row");
    press(&mut a, Btn::A);
    assert!(
        matches!(a.phase(), Phase::GameArt { .. }),
        "{:?}",
        a.phase()
    );
    assert_eq!(detail(&a, "All systems"), "0 of 3");
    assert_eq!(detail(&a, "Game Boy Advance"), "0 of 3");
    assert_eq!(action(&a), Some("Find Missing Art".to_string()));
    let zero = (0..Platform::COUNT + 2)
        .flat_map(|s| (0..3).map(move |i| (s, i)))
        .find(|&(s, i)| a.face_cart(s, i).is_some_and(|c| c.stem == "Zero"))
        .expect("Zero is on a shelf");
    a.set_cart_face(zero.0, zero.1, slot_ui::TexId::from_raw(7));
    press(&mut a, Btn::A);
    until(&mut a, |a| {
        !a.scrape_view().running && a.scrape_view().done == 3
    });
    assert!(
        d.path().join("Labels/GBA/Zero.png").exists(),
        "no label on the card"
    );
    assert_eq!(detail(&a, "All systems"), "1 of 3");
    assert_eq!(list(&a).status, "Added 1 label to the shelves");
    // The label goes on the cart as soon as it is made, and its face is built again with it,
    // so the shelf shows it without slot starting again.
    assert_eq!(
        a.face_cart(zero.0, zero.1).and_then(|c| c.label.clone()),
        Some(d.path().join("Labels").join("GBA").join("Zero.png"))
    );
    assert_eq!(a.take_relabelled(), [zero]);
    press(&mut a, Btn::Start);
    assert!(
        !a.restarting(),
        "START restarted, which labels no longer need"
    );

    // Clear All Art takes it all off again, on a second press only.
    std::fs::create_dir_all(d.path().join("System/Cache/Scraper")).unwrap();
    while list(&a).rows[list(&a).cursor].label != "Clear All Art" {
        press(&mut a, Btn::Down);
    }
    assert_eq!(action(&a), Some("Clear".to_string()));
    press(&mut a, Btn::A);
    assert!(
        d.path().join("Labels/GBA/Zero.png").exists(),
        "one press cleared"
    );
    press(&mut a, Btn::A);
    assert!(!d.path().join("Labels/GBA/Zero.png").exists());
    assert!(!d.path().join("System/Cache/Scraper").exists());
    assert_eq!(list(&a).status, "Took 1 label off the card");
    assert_eq!(detail(&a, "All systems"), "0 of 3");
    assert_eq!(
        a.face_cart(zero.0, zero.1).and_then(|c| c.label.clone()),
        None
    );
    assert_eq!(a.take_relabelled(), [zero], "the face kept its label");
}

#[test]
fn the_footer_shows_wi_fi_once_it_has_joined_a_network() {
    let (_d, mut a) = on_network_list();
    let (wifi, bt) = (slot_ui::TexId::from_raw(901), slot_ui::TexId::from_raw(902));
    a.set_net_faces([wifi, bt, slot_ui::TexId::from_raw(903)]);
    assert!(a.net_icons().is_empty(), "an icon before joining anything");
    let at = row_of(&a, "Cafe Guest");
    go_to_row(&mut a, at);
    press(&mut a, Btn::A);
    until(&mut a, |a| a.wifi_view().connected.is_some());
    assert_eq!(a.net_icons(), [wifi], "no Wi-Fi icon once joined");
}

#[test]
fn a_screenscraper_login_is_typed_in_on_game_art_and_saved_to_the_card() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let set = SlotState {
        clock_set: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &set).expect("write slot.state");
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::MAIN.len() {
        if a.quick_menu() == Some(QuickRow::Online) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    for _ in 0..QuickRow::ONLINE.len() {
        if a.quick_menu() == Some(QuickRow::GameArt) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    assert_eq!(detail(&a, "ScreenScraper"), "Sign in");
    // Up from the first row wraps to the last, the sign in.
    press(&mut a, Btn::Up);
    assert_eq!(action(&a), Some("Sign In".to_string()));
    press(&mut a, Btn::A);
    if a.keyboard().is_none() {
        panic!("no keyboard for the username: {:?}", a.phase());
    }
    for _ in 0..2 {
        press(&mut a, Btn::A);
    }
    press(&mut a, Btn::Start);
    if a.keyboard().is_none() {
        panic!("no keyboard for the password: {:?}", a.phase());
    }
    for _ in 0..4 {
        press(&mut a, Btn::A);
    }
    press(&mut a, Btn::Start);
    assert!(
        matches!(a.phase(), Phase::GameArt { .. }),
        "{:?}",
        a.phase()
    );
    let conf = std::fs::read_to_string(d.path().join(slot::scrape::SS_CONF)).unwrap();
    let user = conf
        .lines()
        .find_map(|l| l.strip_prefix("ssid="))
        .unwrap_or_default();
    assert_eq!(user.chars().count(), 2, "{conf}");
    assert_eq!(detail(&a, "ScreenScraper"), user);
    assert_eq!(
        list(&a).status,
        "Signed in, but ScreenScraper needs unslot's developer ID"
    );
}

#[test]
fn games_syncthing_brings_go_on_the_shelves_as_they_land() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let set = SlotState {
        clock_set: true,
        syncthing: true,
        password: Some("root".into()),
        ..SlotState::default()
    };
    write_slot_state(d.path(), &set).expect("write slot.state");
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    let seated = a.selected_stem().map(str::to_string);
    let gb = d.path().join("Games").join(Platform::Gb.dir_name());
    std::fs::create_dir_all(&gb).unwrap();
    std::fs::write(gb.join("Tetris.gb"), [0u8; 8]).unwrap();
    std::fs::write(d.path().join("Games/GBA/Advance Wars.gba"), [0u8; 8]).unwrap();
    // The pretend Syncthing is looked in on as often as the real one, every few seconds.
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut now = 0;
    let landed = |a: &App| {
        ["Tetris", "Advance Wars"]
            .iter()
            .all(|s| a.carts().any(|c| c.stem == *s))
    };
    while !landed(&a) && Instant::now() < deadline {
        now += 16;
        a.tick_ms(now);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(landed(&a), "the new games never reached the shelves");
    assert_eq!(
        a.selected_stem().map(str::to_string),
        seated,
        "the shelf left the cart it was on"
    );
}

#[test]
fn the_sync_line_says_how_far_how_much_and_how_long() {
    use slot::app::sync_line;
    use slot::services::SyncProgress;
    let gb = 1u64 << 30;
    let line = |need, total, secs_left| {
        sync_line(SyncProgress {
            need,
            total,
            secs_left,
        })
    };
    assert_eq!(
        line(gb * 3 / 2, gb * 3, Some(2100)),
        "Syncing 50% · 1.5 GB left · 35 min"
    );
    assert_eq!(
        line(5 << 20, 10 << 20, Some(30)),
        "Syncing 50% · 5 MB left · under a minute"
    );
    assert_eq!(
        line(gb, gb * 10, Some(7500)),
        "Syncing 90% · 1.0 GB left · 2 h 5 min"
    );
    assert_eq!(
        line(1, 1 << 40, None),
        "Syncing 99% · 1 MB left",
        "never 100% with some to go"
    );
}

#[test]
fn the_cores_page_downloads_a_core_and_removes_it() {
    use slot_store::{Core, CORES_DIR};
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let set = SlotState {
        clock_set: true,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &set).expect("write slot.state");
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::MAIN.len() {
        if a.quick_menu() == Some(QuickRow::Online) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    for _ in 0..QuickRow::ONLINE.len() {
        if a.quick_menu() == Some(QuickRow::Cores) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::Cores), "no Cores row");
    press(&mut a, Btn::A);
    assert!(
        matches!(a.phase(), Phase::CoreDownloads { .. }),
        "{:?}",
        a.phase()
    );
    let n = Core::ALL.iter().filter(|c| c.download_only()).count();
    until(&mut a, |a| list(a).status == format!("0 of {n} downloaded"));
    assert_eq!(detail(&a, "armGBA"), "GBA");
    assert_eq!(detail(&a, "VBA Next"), "GBA");
    assert_eq!(action(&a), Some("Download".to_string()));

    // Move onto manifest-backed VBA Next (past GitHub-sourced armGBA) for the offline SimCores test.
    press(&mut a, Btn::Down);
    press(&mut a, Btn::A);
    until(&mut a, |a| detail(a, "VBA Next") == "Downloaded");
    let file = d.path().join(CORES_DIR).join(Core::VbaNext.file_name());
    assert!(file.is_file(), "the core is not in {CORES_DIR}");
    assert_eq!(list(&a).status, format!("1 of {n} downloaded"));
    assert_eq!(action(&a), None, "A still offers a core already downloaded");

    press(&mut a, Btn::X);
    until(&mut a, |a| detail(a, "VBA Next") == "GBA");
    assert!(!file.exists(), "X left the core on the card");

    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::Cores));
}

#[test]
fn cast_is_offered_with_the_wifi_on_and_casts_to_the_tv_picked() {
    let (_d, mut a) = on_network_list();
    let cast = slot_ui::TexId::from_raw(903);
    a.set_net_faces([
        slot_ui::TexId::from_raw(901),
        slot_ui::TexId::from_raw(902),
        cast,
    ]);
    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::WifiNetworks));
    for _ in 0..QuickRow::NETWORK.len() {
        if a.quick_menu() == Some(QuickRow::Cast) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::Cast), "no Cast row");
    press(&mut a, Btn::A);
    assert!(
        matches!(a.phase(), Phase::Casting { .. }),
        "{:?}",
        a.phase()
    );
    until(&mut a, |a| !list(a).rows.is_empty());
    assert_eq!(list(&a).rows[0].label, "Living Room TV");
    assert_eq!(action(&a).as_deref(), Some("Cast"));
    press(&mut a, Btn::A);
    until(&mut a, |a| list(a).status == "Casting to Living Room TV");
    assert_eq!(list(&a).rows[0].detail, "Casting");
    assert_eq!(action(&a).as_deref(), Some("Stop"));
    assert!(
        a.net_icons().contains(&cast),
        "no cast icon in the footer while casting"
    );
    press(&mut a, Btn::A);
    until(&mut a, |a| {
        list(a).status == "Pick a TV to cast the screen to"
    });
    assert!(
        !a.net_icons().contains(&cast),
        "the cast icon outlived the cast"
    );
}

#[test]
fn cast_is_in_the_menu_over_a_game_and_b_goes_back_to_it() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let set = SlotState {
        cart: Some("Emerald".to_string()),
        clock_set: true,
        wifi: true,
        ..SlotState::default()
    };
    let mut a = app_playing_with_state(d.path(), set);
    assert!(
        matches!(a.phase(), Phase::Playing { .. }),
        "{:?}",
        a.phase()
    );
    a.apply(Action::QuickMenu);
    for _ in 0..QuickRow::PLAY.len() {
        if a.in_game_menu() == Some(QuickRow::PlayCast) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(
        a.in_game_menu(),
        Some(QuickRow::PlayCast),
        "no Cast row over the game"
    );
    press(&mut a, Btn::A);
    assert_eq!(a.in_game_menu(), None);
    until(&mut a, |a| !list(a).rows.is_empty());
    assert_eq!(list(&a).rows[0].label, "Living Room TV");
    press(&mut a, Btn::A);
    until(&mut a, |a| list(a).status == "Casting to Living Room TV");
    press(&mut a, Btn::B);
    assert_eq!(a.in_game_menu(), Some(QuickRow::PlayCast));
    assert!(
        matches!(a.phase(), Phase::Playing { .. }),
        "{:?}",
        a.phase()
    );
}

#[test]
fn cast_is_hidden_with_the_wifi_off() {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let (a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    assert!(a.hidden_rows().contains(&QuickRow::Cast));
    assert!(a.in_game_hidden().contains(&QuickRow::PlayCast));
}

/// Joins Cafe Guest from the network list.
fn join_cafe(a: &mut App) {
    let at = row_of(a, "Cafe Guest");
    go_to_row(a, at);
    press(a, Btn::A);
    until(a, |a| a.wifi_view().connected.is_some());
}

/// Backs out of the pages to the shelf.
fn back_to_shelf(a: &mut App) {
    for _ in 0..6 {
        if matches!(a.phase(), Phase::Shelf) {
            return;
        }
        press(a, Btn::B);
    }
    assert!(matches!(a.phase(), Phase::Shelf), "{:?}", a.phase());
}

#[test]
fn a_new_unslot_found_once_online_is_offered_on_the_shelf_and_select_opens_updates() {
    use slot::update::{SimUpdates, Stage};
    let (d, mut a) = on_network_list();
    std::fs::write(d.path().join("System/version"), "v2.0.0\n").unwrap();
    assert_eq!(a.sync_text(), None);
    join_cafe(&mut a);
    until(&mut a, |a| {
        a.updates_view().unslot.stage == Stage::Available(SimUpdates::UNSLOT.into())
    });
    assert_eq!(
        a.sync_text(),
        Some(format!(
            "unslot {} is out · SELECT to update",
            SimUpdates::UNSLOT
        ))
    );
    back_to_shelf(&mut a);
    press(&mut a, Btn::Select);
    assert!(
        matches!(a.phase(), Phase::Updates { .. }),
        "{:?}",
        a.phase()
    );
    assert_eq!(a.sync_text(), None, "the offer stayed up once seen");
}

#[test]
fn a_newer_baseos_found_once_online_is_fetched_without_asking() {
    use slot::update::{SimUpdates, Stage};
    let (d, mut a) = on_network_list();
    join_cafe(&mut a);
    until(&mut a, |a| {
        a.updates_view().baseos.as_ref().map(|t| &t.stage)
            == Some(&Stage::Ready(SimUpdates::BASEOS.into()))
    });
    let bosupd = format!(
        "baseos-{}-{}.bosupd",
        SimUpdates::TARGET,
        SimUpdates::BASEOS.trim_start_matches('v')
    );
    assert!(
        d.path().join(bosupd).exists(),
        "the BaseOS update is not at the card's root"
    );
}

/// Boots with a stale VBA Next on the card and Auto-Update Cores as given, then joins Wi-Fi.
fn online_with_a_stale_core(auto_cores: bool) -> (tempfile::TempDir, std::path::PathBuf, App) {
    use slot_store::Core;
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    let file = slot::core_downloads::path(d.path(), Core::VbaNext);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"old build").unwrap();
    let set = SlotState {
        clock_set: true,
        wifi: true,
        auto_cores,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &set).expect("write slot.state");
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.apply(Action::QuickMenu);
    for row in [QuickRow::Network, QuickRow::WifiNetworks] {
        for _ in 0..QuickRow::MAIN.len() {
            if a.quick_menu() == Some(row) {
                break;
            }
            press(&mut a, Btn::Down);
        }
        press(&mut a, Btn::A);
    }
    until(&mut a, |a| !a.wifi_view().networks.is_empty());
    join_cafe(&mut a);
    (d, file, a)
}

#[test]
fn with_auto_update_cores_on_a_stale_core_is_fetched_once_online() {
    use slot::core_downloads::SimCores;
    let (_d, file, mut a) = online_with_a_stale_core(true);
    until(&mut a, |_| {
        std::fs::read(&file).ok().as_deref() == Some(SimCores::CORE)
    });
}

#[test]
fn with_auto_update_cores_off_a_stale_core_is_left_alone() {
    let (_d, file, mut a) = online_with_a_stale_core(false);
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut now = 0;
    while Instant::now() < deadline {
        now += 16;
        a.tick_ms(now);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(std::fs::read(&file).unwrap(), b"old build");
}

/// Sends `body` to the upload page at `url` as a phone's browser does, and gives back the reply.
fn send(url: &str, query: &str, body: &[u8]) -> String {
    use std::io::{Read, Write};
    let port = url.trim_end_matches('/').rsplit(':').next().unwrap();
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port.parse::<u16>().unwrap())).unwrap();
    write!(
        s,
        "PUT /upload?{query} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n",
        body.len()
    )
    .unwrap();
    s.write_all(body).unwrap();
    let mut reply = String::new();
    s.read_to_string(&mut reply).unwrap();
    reply
}

#[test]
fn upload_from_phone_sets_a_wallpaper_and_shelves_a_game() {
    use slot_store::WallpaperPick;
    let (d, mut a) = on_network_list();
    join_cafe(&mut a);
    press(&mut a, Btn::B);
    press(&mut a, Btn::B);
    for _ in 0..QuickRow::MAIN.len() {
        if a.quick_menu() == Some(QuickRow::Online) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    press(&mut a, Btn::A);
    for _ in 0..QuickRow::ONLINE.len() {
        if a.quick_menu() == Some(QuickRow::Upload) {
            break;
        }
        press(&mut a, Btn::Down);
    }
    assert_eq!(a.quick_menu(), Some(QuickRow::Upload), "no Upload row");
    press(&mut a, Btn::A);
    let url = match a.page_model() {
        Some(PageModel::Qr(qr)) => qr.url,
        other => panic!("no code to scan: {other:?}"),
    };
    assert!(url.starts_with("http://192.168.1.42:"), "{url}");

    let page = {
        use std::io::{Read, Write};
        let port: u16 = url
            .trim_end_matches('/')
            .rsplit(':')
            .next()
            .unwrap()
            .parse()
            .unwrap();
        let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        s.write_all(b"GET / HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
        let mut page = String::new();
        s.read_to_string(&mut page).unwrap();
        page
    };
    assert!(
        page.contains("Wallpaper") && page.contains("value=\"GBA\""),
        "{page}"
    );

    assert!(send(&url, "to=wallpaper&name=..%2Fevil.png", b"x").contains("400"));
    assert!(send(&url, "to=wallpaper&name=notes.txt", b"x").contains("400"));
    assert!(send(&url, "to=GBA&name=Wrong.nes", b"x").contains("400"));

    let png = b"\x89PNG pretend picture".to_vec();
    let reply = send(&url, "to=wallpaper&name=My%20Beach.png", &png);
    assert!(reply.contains("200 OK"), "{reply}");
    until(&mut a, |a| {
        a.wallpaper() == WallpaperPick::File("My Beach.png".into())
    });
    assert_eq!(
        std::fs::read(d.path().join("Wallpapers/My Beach.png")).unwrap(),
        png
    );
    assert_eq!(
        read_slot_state(d.path()).wallpaper,
        WallpaperPick::File("My Beach.png".into())
    );
    match a.page_model() {
        Some(PageModel::Qr(qr)) => assert_eq!(qr.status, "My Beach.png is the wallpaper now"),
        other => panic!("{other:?}"),
    }

    let reply = send(&url, "to=GBA&name=Advance+Wars.gba", &[0u8; 8]);
    assert!(reply.contains("200 OK"), "{reply}");
    until(
        &mut a,
        |a| matches!(a.page_model(), Some(PageModel::Qr(qr)) if qr.status.contains("Advance Wars")),
    );

    press(&mut a, Btn::B);
    assert_eq!(a.quick_menu(), Some(QuickRow::Upload));
    back_to_shelf(&mut a);
    until(&mut a, |a| a.carts().any(|c| c.stem == "Advance Wars"));
    assert!(d.path().join("Games/GBA/Advance Wars.gba").is_file());
}

/// Boots with a game only the pretend database knows and Art While Asleep as given, joins
/// Wi-Fi, then shuts the lid.
fn asleep_online(art_asleep: bool) -> (tempfile::TempDir, App) {
    let d = tmp_root_with_carts(&["Emerald", "Fusion"]);
    // Eight zero bytes: the game the pretend database knows by its CRC.
    std::fs::write(d.path().join("Games/GBA/Zero.gba"), [0u8; 8]).unwrap();
    let set = SlotState {
        clock_set: true,
        wifi: true,
        art_asleep,
        ..SlotState::default()
    };
    write_slot_state(d.path(), &set).expect("write slot.state");
    let (mut a, _clock) = app_booting_at(d.path(), CLOCK_IS_SET);
    a.apply(Action::QuickMenu);
    for row in [QuickRow::Network, QuickRow::WifiNetworks] {
        for _ in 0..QuickRow::MAIN.len() {
            if a.quick_menu() == Some(row) {
                break;
            }
            press(&mut a, Btn::Down);
        }
        press(&mut a, Btn::A);
    }
    until(&mut a, |a| !a.wifi_view().networks.is_empty());
    join_cafe(&mut a);
    a.apply(Action::LidClose);
    assert!(matches!(a.phase(), Phase::Doze { .. }), "{:?}", a.phase());
    (d, a)
}

#[test]
fn with_art_while_asleep_on_missing_art_is_found_with_the_lid_shut() {
    let (d, mut a) = asleep_online(true);
    until(&mut a, |a| {
        !a.scrape_view().running && a.scrape_view().done == 3
    });
    assert!(d.path().join("Labels/GBA/Zero.png").exists());
    assert!(matches!(a.phase(), Phase::Doze { .. }), "{:?}", a.phase());
}

#[test]
fn with_art_while_asleep_off_the_lid_shut_finds_nothing() {
    let (d, mut a) = asleep_online(false);
    let deadline = Instant::now() + Duration::from_millis(500);
    let mut now = 0;
    while Instant::now() < deadline {
        now += 16;
        a.tick_ms(now);
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(!a.scrape_view().running);
    assert!(!d.path().join("Labels/GBA/Zero.png").exists());
}

#[test]
fn holding_b_and_directions_repeat_while_a_only_repeats_on_delete() {
    let (_d, mut a) = on_network_list();
    press(&mut a, Btn::A);
    assert!(a.keyboard().is_some());

    // Holding A on 'q' types it once and never repeats.
    a.apply(Action::GbaDown(Btn::A));
    for t in (16..=800).step_by(16) {
        a.tick_ms(t);
    }
    a.apply(Action::GbaUp(Btn::A));
    assert_eq!(a.keyboard().unwrap().text(), "q");

    for _ in 0..6 {
        press(&mut a, Btn::A);
    }
    assert_eq!(a.keyboard().unwrap().text().len(), 7);

    // Holding B repeats backspace.
    a.apply(Action::GbaDown(Btn::B));
    for t in (816..=1500).step_by(16) {
        a.tick_ms(t);
    }
    a.apply(Action::GbaUp(Btn::B));
    assert!(a.keyboard().unwrap().text().len() < 4);

    // Holding A on the Delete key also repeats backspace.
    for _ in 0..6 {
        press(&mut a, Btn::A);
    }
    while a.keyboard().unwrap().row() != 0 {
        press(&mut a, Btn::Up);
    }
    while !a.keyboard().unwrap().on_delete() {
        press(&mut a, Btn::Right);
    }
    let before = a.keyboard().unwrap().text().len();
    a.apply(Action::GbaDown(Btn::A));
    for t in (1516..=2200).step_by(16) {
        a.tick_ms(t);
    }
    a.apply(Action::GbaUp(Btn::A));
    assert!(a.keyboard().unwrap().text().len() < before - 2);
}
