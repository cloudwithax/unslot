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

/// Wrapper around `MockCore` that intercepts stick inputs, sidecar calls, state size, and
/// serialize/unserialize failures so integration tests can verify emu-thread behavior directly.
struct SpyCore {
    inner: MockCore,
    sticks_while_linked: Arc<Mutex<Vec<(usize, slot_retro::Sticks)>>>,
    last_sticks: Arc<Mutex<[slot_retro::Sticks; 2]>>,
    sidecar_calls: Option<Arc<Mutex<Vec<u8>>>>,
    pad_state: usize,
    fail_serialize: bool,
    fail_unserialize: bool,
}

impl SpyCore {
    fn new(name: &str, version: &str) -> Self {
        SpyCore {
            inner: MockCore::new().named(name, version),
            sticks_while_linked: Arc::new(Mutex::new(Vec::new())),
            last_sticks: Arc::new(Mutex::new([[0; 4]; 2])),
            sidecar_calls: None,
            pad_state: 0,
            fail_serialize: false,
            fail_unserialize: false,
        }
    }
}

impl RetroCore for SpyCore {
    fn load(&mut self, rom: &std::path::Path) -> Result<(), slot_retro::CoreError> {
        self.inner.load(rom)
    }
    fn run_frame(&mut self, input: ButtonMask) {
        self.inner.run_frame(input);
    }
    fn run_frame_linked(&mut self, p1: ButtonMask, p2: ButtonMask) {
        let current = *self.last_sticks.lock().unwrap();
        let mut log = self.sticks_while_linked.lock().unwrap();
        for (port, s) in current.into_iter().enumerate() {
            if s != [0; 4] {
                log.push((port, s));
            }
        }
        drop(log);
        self.inner.run_frame_linked(p1, p2);
    }
    fn set_sticks(&mut self, port: usize, sticks: slot_retro::Sticks) {
        if let Some(slot) = self.last_sticks.lock().unwrap().get_mut(port) {
            *slot = sticks;
        }
        self.inner.set_sticks(port, sticks);
    }
    fn set_frame_skip(&mut self, skip: bool) {
        self.inner.set_frame_skip(skip);
    }
    fn video_xrgb8888(&self) -> &[u8] {
        self.inner.video_xrgb8888()
    }
    fn take_audio(&mut self) -> Vec<i16> {
        self.inner.take_audio()
    }
    fn serialize(&mut self) -> Result<Vec<u8>, slot_retro::CoreError> {
        if self.fail_serialize {
            return Err(slot_retro::CoreError::State("serialize refused".into()));
        }
        let mut s = self.inner.serialize()?;
        if self.pad_state > 0 {
            s.resize(s.len() + self.pad_state, 0x5a);
        }
        Ok(s)
    }
    fn unserialize(&mut self, data: &[u8]) -> Result<(), slot_retro::CoreError> {
        if self.fail_unserialize {
            return Err(slot_retro::CoreError::State("unserialize refused".into()));
        }
        let head = data.len().min(8);
        self.inner.unserialize(&data[..head])
    }
    fn save_ram(&self) -> Option<Vec<u8>> {
        self.inner.save_ram()
    }
    fn load_save_ram(&mut self, data: &[u8]) -> Result<(), slot_retro::CoreError> {
        self.inner.load_save_ram(data)
    }
    fn av_info(&self) -> slot_retro::AvInfo {
        self.inner.av_info()
    }
    fn core_id(&self) -> (String, String) {
        self.inner.core_id()
    }
    fn memory_region(&mut self, id: u32) -> Option<(*mut u8, usize)> {
        self.inner.memory_region(id)
    }
    fn sidecar(&mut self, msg: &[u8]) -> Option<Vec<u8>> {
        let calls = self.sidecar_calls.as_ref()?;
        let &kind = msg.first()?;
        calls.lock().unwrap().push(kind);
        if kind == 0 {
            // SIDE_START -> acknowledge remote tracker.
            Some(vec![1])
        } else {
            Some(Vec::new())
        }
    }
}

/// Wire that delivers each packet after `delay` (preserving FIFO order), optionally pacing
/// large state packets by `state_chunk_gap` to simulate slow Wi-Fi bandwidth for multi-MB states,
/// and counts how many `KIND_STATE_START` headers crossed from host to joiner.
struct DelayedWire {
    delay: Duration,
    state_chunk_gap: Duration,
    next_state_at: Instant,
    a: VecDeque<(Instant, Vec<u8>)>,
    b: VecDeque<(Instant, Vec<u8>)>,
    host_state_starts: usize,
}

impl DelayedWire {
    fn new(delay: Duration) -> Arc<Mutex<Self>> {
        Self::with_state_gap(delay, Duration::ZERO)
    }

    fn with_state_gap(delay: Duration, state_chunk_gap: Duration) -> Arc<Mutex<Self>> {
        Arc::new(Mutex::new(DelayedWire {
            delay,
            state_chunk_gap,
            next_state_at: Instant::now(),
            a: VecDeque::new(),
            b: VecDeque::new(),
            host_state_starts: 0,
        }))
    }
}

struct DelayedEnd {
    wire: Arc<Mutex<DelayedWire>>,
    first: bool,
}

impl LinkChannel for DelayedEnd {
    fn send(&mut self, _flags: i32, buf: &[u8]) {
        let mut w = self.wire.lock().unwrap();
        let now = Instant::now();
        let mut ready_at = now + w.delay;
        if self.first {
            let kind = buf.first().copied();
            if kind == Some(8) {
                w.host_state_starts += 1;
            }
            if matches!(kind, Some(1 | 2 | 8)) && !w.state_chunk_gap.is_zero() {
                ready_at = ready_at.max(w.next_state_at + w.state_chunk_gap);
                w.next_state_at = ready_at;
            }
            if let Some((last, _)) = w.a.back() {
                ready_at = ready_at.max(*last);
            }
            w.a.push_back((ready_at, buf.to_vec()));
        } else {
            if let Some((last, _)) = w.b.back() {
                ready_at = ready_at.max(*last);
            }
            w.b.push_back((ready_at, buf.to_vec()));
        }
    }

    fn try_recv(&mut self) -> Option<Vec<u8>> {
        let mut w = self.wire.lock().unwrap();
        let q = if self.first { &mut w.b } else { &mut w.a };
        if q.front().is_some_and(|(at, _)| Instant::now() >= *at) {
            q.pop_front().map(|(_, p)| p)
        } else {
            None
        }
    }
}

#[test]
fn analog_sticks_are_zeroed_during_lockstep_netplay() {
    let host_core = SpyCore::new("pcsx_rearmed", "r22");
    let join_core = SpyCore::new("pcsx_rearmed", "r22");
    let host_seen = host_core.sticks_while_linked.clone();
    let join_seen = join_core.sticks_while_linked.clone();
    let host_last = host_core.last_sticks.clone();

    let wire = Arc::new(Mutex::new(Wire::default()));
    let (host, join) = pair_with(
        &wire,
        "mock",
        "mock",
        Box::new(host_core),
        Box::new(join_core),
    );
    host.set_sticks([12_000, -12_000, 6_000, -6_000]);
    join.set_sticks([24_000, -24_000, 3_000, -3_000]);

    wait_for("the pair never stepped together", || {
        host.linked_frames() >= 30 && join.linked_frames() >= 30
    });
    assert!(
        host_seen.lock().unwrap().is_empty(),
        "host received non-zero sticks during netplay: {:?}",
        host_seen.lock().unwrap()
    );
    assert!(
        join_seen.lock().unwrap().is_empty(),
        "joiner received non-zero sticks during netplay: {:?}",
        join_seen.lock().unwrap()
    );

    // Once netplay ends, local sticks reach port 0 again.
    host.end_link();
    wait_for("sticks did not resume after end_link", || {
        host_last.lock().unwrap()[0] == [12_000, -12_000, 6_000, -6_000]
    });
}

struct StubHttp;
impl slot_cheevos::Http for StubHttp {
    fn send(&self, _request: &slot_cheevos::HttpRequest) -> Result<(u16, Vec<u8>), String> {
        Err("offline".into())
    }
}

#[test]
fn cheevos_drops_hardcore_on_joiner_restore_and_resets_both_on_end_link() {
    const SIDE_FRAME: u8 = 1;
    const SIDE_RESET: u8 = 3;
    const SIDE_SOFTCORE: u8 = 4;

    let mut host_core = SpyCore::new("snes9x", "1.63");
    let mut join_core = SpyCore::new("snes9x", "1.63");
    let host_calls = Arc::new(Mutex::new(Vec::new()));
    let join_calls = Arc::new(Mutex::new(Vec::new()));
    host_core.sidecar_calls = Some(host_calls.clone());
    join_core.sidecar_calls = Some(join_calls.clone());

    let host = spawn_play(Box::new(host_core), "mock", Arc::new(Ring::new(4096)));
    let join = spawn_play(Box::new(join_core), "mock", Arc::new(Ring::new(4096)));

    let start = || slot::cheevos::Start {
        account: slot::cheevos::Account {
            user: "player".into(),
            token: "tok".into(),
        },
        console: slot_cheevos::Console::SNES,
        http: Arc::new(StubHttp),
        hardcore: true,
    };
    host.start_cheevos(start());
    join.start_cheevos(start());
    host.set_speed(Speed::Normal);
    join.set_speed(Speed::Normal);

    // Wait for both trackers to start and tick at least one frame.
    wait_for("trackers never started", || {
        host_calls.lock().unwrap().contains(&SIDE_FRAME)
            && join_calls.lock().unwrap().contains(&SIDE_FRAME)
    });

    let wire = Arc::new(Mutex::new(Wire::default()));
    let (to_host, to_join) = ends(&wire);
    host.begin_cable(LinkPlay::Lockstep { player: 0 }, to_host);
    join.begin_cable(LinkPlay::Lockstep { player: 1 }, to_join);

    wait_for("the pair never stepped together", || {
        host.linked_frames() >= 15 && join.linked_frames() >= 15
    });

    // Joiner loaded Host's state: must drop Hardcore and reset delta memory.
    {
        let jc = join_calls.lock().unwrap();
        assert!(
            jc.contains(&SIDE_SOFTCORE),
            "joiner did not drop Hardcore on state restore: {jc:?}"
        );
        assert!(
            jc.contains(&SIDE_RESET),
            "joiner did not reset tracker on state restore: {jc:?}"
        );
    }
    // Host kept its own state: must NOT drop Hardcore.
    {
        let hc = host_calls.lock().unwrap();
        assert!(
            !hc.contains(&SIDE_SOFTCORE),
            "host dropped Hardcore without loading foreign state: {hc:?}"
        );
    }

    // Clear recorded calls before ending the link so we observe end-of-link resets directly.
    host_calls.lock().unwrap().clear();
    join_calls.lock().unwrap().clear();
    host.end_link();
    join.end_link();

    wait_for("trackers did not reset on end_link", || {
        host_calls.lock().unwrap().contains(&SIDE_RESET)
            && join_calls.lock().unwrap().contains(&SIDE_RESET)
    });
}

#[test]
fn large_slow_initial_state_transfer_does_not_trip_link_lost() {
    // 300 KB state -> 6 chunks paced at 250 ms each (> 1.5 s total, well over QUIET_FRAMES = 60).
    let mut host_core = SpyCore::new("pcsx_rearmed", "r22");
    host_core.pad_state = 300_000;
    let join_core = SpyCore::new("pcsx_rearmed", "r22");

    let wire = DelayedWire::with_state_gap(Duration::from_millis(25), Duration::from_millis(250));
    let host = spawn_play(Box::new(host_core), "mock", Arc::new(Ring::new(4096)));
    let join = spawn_play(Box::new(join_core), "mock", Arc::new(Ring::new(4096)));
    host.begin_cable(
        LinkPlay::Lockstep { player: 0 },
        Box::new(DelayedEnd {
            wire: wire.clone(),
            first: true,
        }),
    );
    join.begin_cable(
        LinkPlay::Lockstep { player: 1 },
        Box::new(DelayedEnd {
            wire: wire.clone(),
            first: false,
        }),
    );
    host.set_speed(Speed::Normal);
    join.set_speed(Speed::Normal);

    wait_for("pair with slow large state transfer never stepped", || {
        assert!(
            !host.link_lost(),
            "host falsely tripped link_lost during setup"
        );
        assert!(
            !join.link_lost(),
            "joiner falsely tripped link_lost during setup"
        );
        host.linked_frames() >= 10 && join.linked_frames() >= 10
    });
    assert_eq!(host.netplay_fail(), None);
    assert_eq!(join.netplay_fail(), None);
}

#[test]
fn resync_under_simulated_wifi_latency_recovers_in_one_shot_and_stays_synced() {
    // 35 ms one-way latency (70 ms RTT): Host is multiple frames ahead when Joiner's sum arrives.
    // After a single deliberate divergence on Joiner, Host must resync ONCE (no double-send),
    // realign both cores to the exact resync frame, and run CHECK_FRAMES * 6 (> MAX_DRIFTS)
    // with zero further resyncs and no refusal.
    let drift = Arc::new(AtomicBool::new(true));
    let wire = DelayedWire::new(Duration::from_millis(35));
    let host = spawn_play(named("snes9x", "1.63"), "mock", Arc::new(Ring::new(4096)));
    let join = spawn_play(
        Box::new(MockCore::new().named("snes9x", "1.63").drifting(drift)),
        "mock",
        Arc::new(Ring::new(4096)),
    );
    host.begin_cable(
        LinkPlay::Lockstep { player: 0 },
        Box::new(DelayedEnd {
            wire: wire.clone(),
            first: true,
        }),
    );
    join.begin_cable(
        LinkPlay::Lockstep { player: 1 },
        Box::new(DelayedEnd {
            wire: wire.clone(),
            first: false,
        }),
    );
    host.set_speed(Speed::Normal);
    join.set_speed(Speed::Normal);

    let target = slot::cable::CHECK_FRAMES * 6;
    wait_for("delayed pair never ran past 6 check intervals", || {
        assert_eq!(host.netplay_fail(), None, "host failed under Wi-Fi latency");
        assert_eq!(
            join.netplay_fail(),
            None,
            "joiner failed under Wi-Fi latency"
        );
        host.linked_frames() >= target && join.linked_frames() >= target
    });

    assert_eq!(host.netplay_resyncs(), 1, "expected exactly 1 host resync");
    assert_eq!(join.netplay_resyncs(), 1, "expected exactly 1 join resync");
    // 1 initial state transfer + 1 resync state transfer = 2 total (no double-send).
    assert_eq!(
        wire.lock().unwrap().host_state_starts,
        2,
        "host sent state more than once for a single resync"
    );
}

#[test]
fn second_session_resets_linked_and_resync_counters() {
    let drift = Arc::new(AtomicBool::new(true));
    let wire1 = Arc::new(Mutex::new(Wire::default()));
    let (host, join) = pair_with(
        &wire1,
        "mock",
        "mock",
        named("snes9x", "1.63"),
        Box::new(MockCore::new().named("snes9x", "1.63").drifting(drift)),
    );
    wait_for("first session never resynced", || {
        host.netplay_resyncs() >= 1 && host.linked_frames() >= slot::cable::CHECK_FRAMES
    });

    host.end_link();
    join.end_link();
    wait_for("end_link never cleared counters", || {
        host.linked_frames() == 0
            && host.netplay_resyncs() == 0
            && join.linked_frames() == 0
            && join.netplay_resyncs() == 0
    });

    // Start a clean second session on the same running cores.
    let wire2 = Arc::new(Mutex::new(Wire::default()));
    let (to_host, to_join) = ends(&wire2);
    host.begin_cable(LinkPlay::Lockstep { player: 0 }, to_host);
    join.begin_cable(LinkPlay::Lockstep { player: 1 }, to_join);

    wait_for("second session never stepped", || {
        host.linked_frames() >= 20 && join.linked_frames() >= 20
    });
    assert_eq!(host.netplay_resyncs(), 0, "stale resync count survived");
    assert_eq!(join.netplay_resyncs(), 0, "stale resync count survived");
    assert!(
        host.linked_frames() < slot::cable::CHECK_FRAMES,
        "stale linked frame count survived: {}",
        host.linked_frames()
    );
}

#[test]
fn host_serialize_failure_notifies_joiner_and_does_not_prime() {
    let mut host_core = SpyCore::new("snes9x", "1.63");
    host_core.fail_serialize = true;
    let join_core = SpyCore::new("snes9x", "1.63");

    let wire = Arc::new(Mutex::new(Wire::default()));
    let (host, join) = pair_with(
        &wire,
        "mock",
        "mock",
        Box::new(host_core),
        Box::new(join_core),
    );

    wait_for("serialize refusal did not reach both ends", || {
        host.netplay_fail() == Some(Reject::State) && join.netplay_fail() == Some(Reject::State)
    });
    assert_eq!(
        (host.linked_frames(), join.linked_frames()),
        (0, 0),
        "host primed or stepped after serialize failure"
    );
}

#[test]
fn joiner_unserialize_failure_notifies_host() {
    let host_core = SpyCore::new("snes9x", "1.63");
    let mut join_core = SpyCore::new("snes9x", "1.63");
    join_core.fail_unserialize = true;

    let wire = Arc::new(Mutex::new(Wire::default()));
    let (host, join) = pair_with(
        &wire,
        "mock",
        "mock",
        Box::new(host_core),
        Box::new(join_core),
    );

    wait_for("unserialize refusal did not reach both ends", || {
        join.netplay_fail() == Some(Reject::State) && host.netplay_fail() == Some(Reject::State)
    });
}

#[test]
fn drift_lost_notifies_peer_as_drift_rejection() {
    let spoil = Arc::new(AtomicBool::new(true));
    let wire = Arc::new(Mutex::new(Wire::default()));
    let (host, join) = pair_with(
        &wire,
        "mock",
        "mock",
        named("snes9x", "1.63"),
        Box::new(MockCore::new().named("snes9x", "1.63").spoiling(spoil)),
    );
    wait_for("both ends did not report Reject::Drift", || {
        host.netplay_fail() == Some(Reject::Drift) && join.netplay_fail() == Some(Reject::Drift)
    });
}
