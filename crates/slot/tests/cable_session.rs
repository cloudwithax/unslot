mod common;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use slot::audio::Ring;
use slot::cable::Reject;
use slot::emu::{CoreState, EmuHandle, LinkPlay, Speed};
use slot_retro::{ButtonMask, LinkChannel, MockCore, RetroCore};

#[derive(Default)]
struct Wire {
    a: VecDeque<Vec<u8>>,
    b: VecDeque<Vec<u8>>,
}

struct End {
    wire: Arc<Mutex<Wire>>,
    first: bool,
}

impl LinkChannel for End {
    fn send(&mut self, _flags: i32, buf: &[u8]) {
        let mut w = self.wire.lock().unwrap();
        match self.first {
            true => w.a.push_back(buf.to_vec()),
            false => w.b.push_back(buf.to_vec()),
        }
    }
    fn try_recv(&mut self) -> Option<Vec<u8>> {
        let mut w = self.wire.lock().unwrap();
        match self.first {
            true => w.b.pop_front(),
            false => w.a.pop_front(),
        }
    }
}

fn spawn(ring: Arc<Ring>) -> EmuHandle {
    let emu = EmuHandle::spawn(
        Box::new(MockCore::new()),
        PathBuf::from("mock"),
        ring,
        None,
        None,
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    while emu.state() == CoreState::Loading {
        assert!(Instant::now() < deadline, "the core never settled");
        std::thread::sleep(Duration::from_millis(5));
    }
    emu
}

#[test]
fn a_cable_session_steps_both_consoles() {
    let wire = Arc::new(Mutex::new(Wire::default()));
    let host = spawn(Arc::new(Ring::new(4096)));
    let join = spawn(Arc::new(Ring::new(4096)));

    host.begin_cable(
        LinkPlay::Paired { player: 0 },
        Box::new(End {
            wire: wire.clone(),
            first: true,
        }),
    );
    join.begin_cable(
        LinkPlay::Paired { player: 1 },
        Box::new(End {
            wire: wire.clone(),
            first: false,
        }),
    );
    host.set_speed(Speed::Normal);
    join.set_speed(Speed::Normal);

    let deadline = Instant::now() + Duration::from_secs(5);
    while host.linked_frames() < 30 || join.linked_frames() < 30 {
        assert!(
            Instant::now() < deadline,
            "the pair stalled at host {} / joiner {} linked frames",
            host.linked_frames(),
            join.linked_frames()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_joiner_runs_the_hosts_machine_and_not_its_own() {
    let wire = Arc::new(Mutex::new(Wire::default()));
    let host = spawn(Arc::new(Ring::new(4096)));
    let join = spawn(Arc::new(Ring::new(4096)));

    join.set_speed(Speed::Normal);
    let deadline = Instant::now() + Duration::from_secs(5);
    while join.published_count() < 20 {
        assert!(Instant::now() < deadline, "the joiner never ran alone");
        std::thread::sleep(Duration::from_millis(10));
    }
    join.set_speed(Speed::Paused);

    host.begin_cable(
        LinkPlay::Paired { player: 0 },
        Box::new(End {
            wire: wire.clone(),
            first: true,
        }),
    );
    join.begin_cable(
        LinkPlay::Paired { player: 1 },
        Box::new(End {
            wire: wire.clone(),
            first: false,
        }),
    );
    host.set_speed(Speed::Normal);
    join.set_speed(Speed::Normal);

    let deadline = Instant::now() + Duration::from_secs(10);
    while join.linked_frames() < 20 {
        assert!(
            Instant::now() < deadline,
            "the joiner never started: {} linked frames",
            join.linked_frames()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_peer_that_never_speaks_stalls_rather_than_guessing() {
    let wire = Arc::new(Mutex::new(Wire::default()));
    let lonely = spawn(Arc::new(Ring::new(4096)));
    lonely.begin_cable(
        LinkPlay::Paired { player: 0 },
        Box::new(End {
            wire: wire.clone(),
            first: true,
        }),
    );
    lonely.set_speed(Speed::Normal);

    let deadline = Instant::now() + Duration::from_secs(5);
    while !lonely.link_lost() {
        assert!(
            Instant::now() < deadline,
            "a silent peer was never reported lost; linked frames {}",
            lonely.linked_frames()
        );
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(
        lonely.linked_frames() <= slot::cable::DELAY,
        "it ran {} frames with nobody on the other end",
        lonely.linked_frames()
    );
}

// A lockstep session: two copies of one core, on two devices, with one pad each. Everything
// below the cable's own half of the protocol is the same as for mGBA's pair, so what these
// check is what is new: the handshake, the two ports, and the memory checks behind a resync.

fn spawn_play(core: Box<dyn RetroCore>, rom: &str, ring: Arc<Ring>) -> EmuHandle {
    let emu = EmuHandle::spawn(core, PathBuf::from(rom), ring, None, None);
    let deadline = Instant::now() + Duration::from_secs(5);
    while emu.state() == CoreState::Loading {
        assert!(Instant::now() < deadline, "the core never settled");
        std::thread::sleep(Duration::from_millis(5));
    }
    emu
}

fn named(name: &str, version: &str) -> Box<dyn RetroCore> {
    Box::new(MockCore::new().named(name, version))
}

fn ends(wire: &Arc<Mutex<Wire>>) -> (Box<dyn LinkChannel>, Box<dyn LinkChannel>) {
    let end = |first| {
        Box::new(End {
            wire: wire.clone(),
            first,
        }) as Box<dyn LinkChannel>
    };
    (end(true), end(false))
}

/// A host and a joiner agreed on the same core and the same game file, wired to each other.
fn pair_with(
    wire: &Arc<Mutex<Wire>>,
    host_rom: &str,
    join_rom: &str,
    host: Box<dyn RetroCore>,
    join: Box<dyn RetroCore>,
) -> (EmuHandle, EmuHandle) {
    let (to_host, to_join) = ends(wire);
    let host = spawn_play(host, host_rom, Arc::new(Ring::new(4096)));
    let join = spawn_play(join, join_rom, Arc::new(Ring::new(4096)));
    host.begin_cable(LinkPlay::Lockstep { player: 0 }, to_host);
    join.begin_cable(LinkPlay::Lockstep { player: 1 }, to_join);
    host.set_speed(Speed::Normal);
    join.set_speed(Speed::Normal);
    (host, join)
}

fn wait_for(what: &str, mut done: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !done() {
        assert!(Instant::now() < deadline, "{what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn a_lockstep_pair() -> (EmuHandle, EmuHandle, Arc<Mutex<Wire>>) {
    let wire = Arc::new(Mutex::new(Wire::default()));
    let (host, join) = pair_with(
        &wire,
        "mock",
        "mock",
        named("snes9x", "1.63"),
        named("snes9x", "1.63"),
    );
    (host, join, wire)
}

#[test]
fn a_lockstep_session_agrees_and_steps_both_machines() {
    let (host, join, _wire) = a_lockstep_pair();
    wait_for("the pair never stepped together", || {
        host.linked_frames() >= 30 && join.linked_frames() >= 30
    });
    assert_eq!(host.netplay_fail(), None);
    assert_eq!(join.netplay_fail(), None);
}

#[test]
fn a_lockstep_session_whose_cores_differ_is_refused() {
    let wire = Arc::new(Mutex::new(Wire::default()));
    let (host, join) = pair_with(
        &wire,
        "mock",
        "mock",
        named("snes9x", "1.63"),
        named("snes9x2010", "1.63"),
    );
    wait_for("the pair was never refused", || {
        host.netplay_fail().is_some() && join.netplay_fail().is_some()
    });
    assert_eq!(host.netplay_fail(), Some(Reject::Core));
    assert_eq!(join.netplay_fail(), Some(Reject::Core));
    assert_eq!(
        (host.linked_frames(), join.linked_frames()),
        (0, 0),
        "a refused pair ran frames"
    );
}

#[test]
fn a_lockstep_session_whose_games_differ_is_refused() {
    let d = tempfile::tempdir().expect("tempdir");
    let mine = d.path().join("mine.sfc");
    let theirs = d.path().join("theirs.sfc");
    std::fs::write(&mine, b"one snes game").expect("write");
    std::fs::write(&theirs, b"another snes game").expect("write");

    let wire = Arc::new(Mutex::new(Wire::default()));
    let (host, join) = pair_with(
        &wire,
        mine.to_str().unwrap(),
        theirs.to_str().unwrap(),
        named("snes9x", "1.63"),
        named("snes9x", "1.63"),
    );
    wait_for("the pair was never refused", || {
        host.netplay_fail().is_some() && join.netplay_fail().is_some()
    });
    assert_eq!(host.netplay_fail(), Some(Reject::Rom));
    assert_eq!(join.netplay_fail(), Some(Reject::Rom));
}

#[test]
fn a_lockstep_session_pairs_two_spoiled_machines_apart_for_good() {
    // Two devices on different dumps of the same game: the handshake cannot see it if the two
    // files match at both ends, and the memory checks part the two for good rather than
    // resyncing for ever.
    let spoil = Arc::new(AtomicBool::new(true));
    let wire = Arc::new(Mutex::new(Wire::default()));
    let (host, join) = pair_with(
        &wire,
        "mock",
        "mock",
        named("snes9x", "1.63"),
        Box::new(MockCore::new().named("snes9x", "1.63").spoiling(spoil)),
    );
    wait_for("the pair was never given up on", || {
        host.netplay_fail() == Some(Reject::Drift)
    });
    // It put the two back together on every check it caught the spot on, up to the one it gave
    // up on: the machine neither end can bring back into line.
    assert_eq!(host.netplay_resyncs(), slot::cable::MAX_DRIFTS - 1);
    assert!(join.linked_frames() > 0, "it never ran at all");
}

#[test]
fn a_lockstep_pair_that_drifts_is_put_back_together_and_carries_on() {
    // A core that steps its machine on alone leaves the two out of step: the checks catch it,
    // the host's machine goes over again, and the pair carries on with no refusal.
    let drift = Arc::new(AtomicBool::new(true));
    let wire = Arc::new(Mutex::new(Wire::default()));
    let (host, join) = pair_with(
        &wire,
        "mock",
        "mock",
        named("snes9x", "1.63"),
        Box::new(MockCore::new().named("snes9x", "1.63").drifting(drift)),
    );
    wait_for("the drift was never caught", || {
        host.netplay_resyncs() + join.netplay_resyncs() > 0
    });
    assert_eq!(host.netplay_fail(), None, "a drift it caught was fatal");
    assert_eq!(join.netplay_fail(), None, "a drift it caught was fatal");
    wait_for("the pair never carried on", || {
        host.linked_frames() > slot::cable::CHECK_FRAMES * 2
    });
    assert_eq!(join.netplay_fail(), None, "the pair drifted apart again");
}

#[test]
fn each_end_holds_its_own_pad() {
    // The two pads reach the two machines the right way round, which the pair's own memory
    // checks say: each end's machine is the other's, so a swapped port is a drift.
    let (host, join, _wire) = a_lockstep_pair();
    host.set_input(ButtonMask(ButtonMask::A));
    join.set_input(ButtonMask(ButtonMask::B));
    let settled = slot::cable::CHECK_FRAMES * 2;
    wait_for("the pair never ran a check", || {
        host.linked_frames() > settled && join.linked_frames() > settled
    });
    assert_eq!(
        host.netplay_fail(),
        None,
        "the pads went to the wrong ports"
    );
    assert_eq!(
        (host.netplay_resyncs(), join.netplay_resyncs()),
        (0, 0),
        "a check found the two machines apart"
    );
}

#[test]
fn a_lockstep_session_runs_over_a_real_socket() {
    let port = common::free_port();
    let listener =
        std::thread::spawn(move || slot::link_net::TcpLink::host("127.0.0.1", port).expect("host"));
    std::thread::sleep(Duration::from_millis(150));
    let join_link = slot::link_net::TcpLink::join("127.0.0.1", port).expect("join");
    let host_link = listener.join().expect("host thread");

    let host = spawn_play(named("snes9x", "1.63"), "mock", Arc::new(Ring::new(4096)));
    let join = spawn_play(named("snes9x", "1.63"), "mock", Arc::new(Ring::new(4096)));
    host.begin_cable(LinkPlay::Lockstep { player: 0 }, Box::new(host_link));
    join.begin_cable(LinkPlay::Lockstep { player: 1 }, Box::new(join_link));
    host.set_speed(Speed::Normal);
    join.set_speed(Speed::Normal);

    wait_for("the pair never stepped together over TCP", || {
        host.linked_frames() >= 30 && join.linked_frames() >= 30
    });
    assert_eq!(host.netplay_fail(), None);
    assert_eq!(join.netplay_fail(), None);
}

#[test]
fn a_lockstep_host_sends_its_machine_once_the_handshake_is_made() {
    let (host, join, _wire) = a_lockstep_pair();
    wait_for("the joiner never took the host's machine", || {
        join.linked_frames() >= 1
    });
    assert!(host.linked_frames() >= join.linked_frames());
}
