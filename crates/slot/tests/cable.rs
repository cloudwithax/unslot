use slot::cable::{decode, encode, Cable, DELAY};
use slot_retro::ButtonMask;

const A: ButtonMask = ButtonMask(ButtonMask::A);
const B: ButtonMask = ButtonMask(ButtonMask::B);

#[test]
fn a_fresh_cable_can_run_the_delay_before_the_peer_says_anything() {
    let mut c = Cable::new(0);
    for _ in 0..DELAY {
        assert!(c.ready().is_some(), "a seeded frame needed the peer");
        c.advance();
    }
    assert!(
        c.ready().is_none(),
        "it ran past the seed without the peer's masks"
    );
}

#[test]
fn a_sampled_mask_is_stamped_for_a_later_frame() {
    let mut c = Cable::new(0);
    let (frame, mask) = decode(&c.sample(A)).expect("its own packet did not parse");
    assert_eq!(frame, DELAY);
    assert_eq!(mask, A);
}

#[test]
fn each_end_reports_the_pair_in_port_order() {
    let mut p0 = Cable::new(0);
    let mut p1 = Cable::new(1);
    p1.prime();
    for _ in 0..DELAY {
        let a = p0.sample(A);
        let b = p1.sample(B);
        assert!(p0.accept(&b));
        assert!(p1.accept(&a));
        p0.advance();
        p1.advance();
    }

    assert_eq!(p0.ready(), Some((A, B)), "player 0 read the pair swapped");
    assert_eq!(
        p1.ready(),
        Some((A, B)),
        "player 1 disagreed with player 0 about port order"
    );
}

#[test]
fn a_frame_waits_rather_than_guessing_a_missing_mask() {
    let mut c = Cable::new(0);
    for _ in 0..DELAY {
        c.sample(A);
        c.advance();
    }
    c.sample(A);
    assert!(c.ready().is_none(), "it ran without the peer's mask");
    c.stall();
    c.stall();
    assert_eq!(c.stalled(), 2);

    assert!(c.accept(&encode(DELAY, B)));
    assert_eq!(c.ready(), Some((A, B)));
    c.advance();
    assert_eq!(c.stalled(), 0, "the stall count survived a frame running");
}

#[test]
fn both_ends_agree_on_every_frame() {
    let mut p0 = Cable::new(0);
    let mut p1 = Cable::new(1);
    p1.prime();
    let script = [A, B, A, ButtonMask::default(), B, B, A];

    let mut seen0 = Vec::new();
    let mut seen1 = Vec::new();
    for (i, m) in script.iter().enumerate() {
        let a = p0.sample(*m);
        let b = p1.sample(script[script.len() - 1 - i]);
        p0.accept(&b);
        p1.accept(&a);
        if let Some(pair) = p0.ready() {
            seen0.push(pair);
            p0.advance();
        }
        if let Some(pair) = p1.ready() {
            seen1.push(pair);
            p1.advance();
        }
    }
    assert_eq!(seen0, seen1, "the two ends ran different frames");
    assert!(seen0.len() >= script.len() - DELAY as usize);
}

#[test]
fn junk_and_duplicates_are_dropped_rather_than_raised() {
    let mut c = Cable::new(0);
    assert!(!c.accept(&[9, 2, 3]), "a short packet was taken");
    assert!(!c.accept(&[]), "an empty packet was taken");
    for _ in 0..DELAY {
        c.sample(B);
        c.advance();
    }
    assert!(c.accept(&encode(DELAY, A)));
    c.sample(B);
    assert_eq!(c.ready(), Some((B, A)));
    c.advance();
    assert!(
        !c.accept(&encode(DELAY, A)),
        "a mask for a frame already run was taken back in"
    );
}

#[test]
fn a_stall_does_not_add_to_the_input_delay() {
    let mut c = Cable::new(0);
    for _ in 0..DELAY {
        c.sample(A);
        c.advance();
    }
    let (stamped, _) = decode(&c.sample(B)).expect("packet");
    let ahead = stamped - c.frame();

    for _ in 0..20 {
        c.sample(ButtonMask::default());
        c.stall();
    }
    assert_eq!(c.stalled(), 20);

    let (stamped, mask) = decode(&c.sample(ButtonMask::default())).expect("packet");
    assert_eq!(
        stamped - c.frame(),
        ahead,
        "the input delay grew across a stall: masks are being stamped per present again"
    );
    assert_eq!(
        mask, B,
        "a decided mask was revised, which desyncs the pair"
    );
}

#[test]
fn a_joiner_runs_nothing_until_it_has_the_hosts_machine() {
    let mut join = Cable::new(1);
    assert!(!join.primed(), "a fresh joiner claimed to be ready");
    assert!(
        join.ready().is_none(),
        "the joiner ran a seeded frame on its own machine"
    );

    let state: Vec<u8> = (0..150_000u32).map(|n| n as u8).collect();
    let packets = slot::cable::state_packets(&state);
    assert!(packets.len() > 1, "a state this size must be cut up");
    for (i, p) in packets.iter().enumerate() {
        assert!(p.len() <= 65_535, "chunk {i} cannot cross the wire");
        assert!(join.accept(p));
        if i + 1 < packets.len() {
            assert!(
                join.take_state().is_none(),
                "a part was taken for the whole"
            );
        }
    }
    assert_eq!(join.take_state().as_deref(), Some(state.as_slice()));
    assert!(
        join.take_state().is_none(),
        "the state was handed over twice"
    );

    join.prime();
    assert!(join.ready().is_some(), "priming did not let the frames run");
}

#[test]
fn a_host_is_ready_from_the_start() {
    let host = Cable::new(0);
    assert!(host.primed());
    assert!(host.ready().is_some());
}

#[test]
fn a_state_chunk_is_never_read_as_a_button_mask() {
    let mut c = Cable::new(0);
    for p in slot::cable::state_packets(&[9u8; 32]) {
        assert!(decode(&p).is_none(), "a state chunk parsed as a mask");
        assert!(c.accept(&p));
    }
    assert!(c.accept(&encode(DELAY, A)));
}

#[test]
fn a_stall_during_the_swap_is_not_a_lost_peer() {
    let mut host = Cable::new(0);
    assert!(
        !host.armed(),
        "the host armed before the joiner said it was running"
    );
    for _ in 0..200 {
        host.stall();
    }
    assert!(
        !host.armed(),
        "a long swap was read as a peer that vanished"
    );

    assert!(host.accept(&slot::cable::ready_packet()));
    assert!(host.armed(), "the joiner said it was ready and was ignored");
}

#[test]
fn a_joiner_is_not_armed_until_it_has_restored() {
    let mut join = Cable::new(1);
    assert!(!join.armed(), "an unprimed joiner armed");
    join.prime();
    assert!(join.armed(), "the joiner never armed after restoring");
}

// The lockstep session's own half of the protocol: two copies of one core, which have to agree
// on what they are running before either one's machine goes over, and are checked against each
// other as they go.

use slot::cable::{
    compare, reject_packet, rom_sum, sum_packet, Cable as Lockstep, Drift, Handshake, Hello,
    MAX_DRIFTS, PROTOCOL, RESEND,
};

fn hello(core: &str, version: &str, rom: Option<(u32, u64)>) -> Hello {
    Hello {
        protocol: PROTOCOL,
        core: core.to_string(),
        version: version.to_string(),
        rom,
    }
}

/// A pair of lockstep ends that have already agreed with each other.
fn agreed(player: u8) -> Lockstep {
    let mut c = Lockstep::lockstep(player);
    c.arm(hello("snes9x", "1.63", Some((0x1234_5678, 1024))));
    assert!(c.accept(&hello("snes9x", "1.63", Some((0x1234_5678, 1024))).encode()));
    assert_eq!(c.take_handshake(), Some(Handshake::Agreed));
    c
}

#[test]
fn a_hello_survives_the_wire() {
    let sent = hello(
        "genesis_plus_gx",
        "Genesis Plus GX v1.7.4",
        Some((0xdead_beef, 3)),
    );
    assert_eq!(Hello::decode(&sent.encode()), Some(sent));
}

#[test]
fn a_hello_that_is_not_a_hello_is_not_read() {
    assert_eq!(Hello::decode(&[]), None);
    assert_eq!(Hello::decode(&[1, 2, 3]), None);
    let mut cut = hello("snes9x", "1.63", Some((1, 2))).encode();
    cut.pop();
    assert_eq!(Hello::decode(&cut), None);
    assert_eq!(Hello::decode(&encode(DELAY, A)), None);
}

#[test]
fn ends_that_run_the_same_thing_agree() {
    let theirs = hello("fceumm", "1.0", Some((7, 8)));
    assert_eq!(
        compare(&hello("fceumm", "1.0", Some((7, 8))), &theirs),
        None
    );
}

#[test]
fn another_protocol_another_core_another_game_or_another_dump_is_refused() {
    let theirs = hello("fceumm", "1.0", Some((7, 8)));
    let mut other = hello("fceumm", "1.0", Some((7, 8)));
    other.protocol = PROTOCOL + 1;
    assert_eq!(
        compare(&other, &theirs),
        Some(slot::cable::Reject::Protocol)
    );

    assert_eq!(
        compare(&hello("nestopia", "1.0", Some((7, 8))), &theirs),
        Some(slot::cable::Reject::Core)
    );
    assert_eq!(
        compare(&hello("fceumm", "2.0", Some((7, 8))), &theirs),
        Some(slot::cable::Reject::Core)
    );
    assert_eq!(
        compare(&hello("fceumm", "1.0", Some((9, 8))), &theirs),
        Some(slot::cable::Reject::Rom)
    );
    assert_eq!(
        compare(&hello("fceumm", "1.0", Some((7, 9))), &theirs),
        Some(slot::cable::Reject::Rom)
    );
    assert_eq!(
        compare(&hello("fceumm", "1.0", None), &theirs),
        Some(slot::cable::Reject::Rom)
    );
}

#[test]
fn a_game_neither_end_could_read_matches_the_other() {
    assert_eq!(
        compare(&hello("fceumm", "1.0", None), &hello("fceumm", "1.0", None)),
        None
    );
}

#[test]
fn a_peer_that_does_not_handshake_is_refused() {
    // mGBA's pair sends no handshake, so a lockstep end that meets one cannot play with it.
    let mut cable = Cable::new(0);
    assert!(cable.accept(&hello("mgba", "0.10", None).encode()));
    assert_eq!(
        cable.take_handshake(),
        Some(Handshake::Refused(slot::cable::Reject::Protocol))
    );
}

#[test]
fn a_refusal_carries_the_reason_and_is_read_once() {
    let mut cable = Lockstep::lockstep(1);
    cable.arm(hello("snes9x", "1.63", Some((1, 2))));
    assert!(cable.accept(&hello("snes9x", "1.63", Some((3, 4))).encode()));
    assert_eq!(
        cable.take_handshake(),
        Some(Handshake::Refused(slot::cable::Reject::Rom))
    );
    assert_eq!(cable.take_handshake(), None, "the refusal came twice");

    let mut cable = Lockstep::lockstep(1);
    assert!(cable.accept(&reject_packet(slot::cable::Reject::Core)));
    assert_eq!(
        cable.take_handshake(),
        Some(Handshake::Refused(slot::cable::Reject::Core))
    );
}

#[test]
fn a_lockstep_host_runs_nothing_until_the_handshake_is_made() {
    // The machine it sends is the one the joiner carries on from, so it has to be the machine
    // at frame zero: the host may not walk frames before it is sent.
    let mut host = Lockstep::lockstep(0);
    assert!(!host.primed(), "the host ran before the handshake");
    assert!(host.ready().is_none());
    host.prime();
    assert!(host.primed());
}

#[test]
fn an_end_that_agrees_knows_the_session_is_a_lockstep_one() {
    assert!(agreed(0).lockstep_session());
    assert!(!Cable::new(0).lockstep_session());
}

#[test]
fn the_two_ends_compare_a_sum_of_their_machines() {
    let mut host = agreed(0);
    let mut join = agreed(1);
    host.sum(180, 0xabc);
    assert_eq!(host.take_drift(), None, "it compared with no peer's sum");
    // The joiner's machine is the host's, so its sum is the same.
    join.sum(180, 0xabc);
    assert!(join.accept(&sum_packet(180, 0xabc)));
    assert_eq!(join.take_drift(), Some(Drift::Ok));
    assert!(host.accept(&sum_packet(180, 0xabc)));
    assert_eq!(host.take_drift(), Some(Drift::Ok));
}

#[test]
fn a_drift_is_caught_once_and_a_resync_asked_for() {
    let mut host = agreed(0);
    assert!(host.accept(&sum_packet(180, 0x1111)));
    assert_eq!(host.take_drift(), None, "it compared before saying its own");
    host.sum(180, 0x2222);
    assert_eq!(host.take_drift(), Some(Drift::Resync));
    assert_eq!(host.resyncs(), 1);
    assert_eq!(host.take_drift(), None, "the drift came twice");
}

#[test]
fn sums_for_other_frames_are_not_compared() {
    let mut host = agreed(0);
    assert!(host.accept(&sum_packet(360, 0x1111)));
    host.sum(180, 0x2222);
    assert_eq!(host.take_drift(), None);
    host.sum(360, 0x1111);
    assert_eq!(host.take_drift(), Some(Drift::Ok));
}

#[test]
fn a_pair_that_agrees_again_is_not_given_up_on() {
    let mut host = agreed(0);
    for _ in 0..MAX_DRIFTS * 3 {
        host.sum(180, 1);
        assert!(host.accept(&sum_packet(180, 2)));
        assert_eq!(host.take_drift(), Some(Drift::Resync));
        host.sum(180, 3);
        assert!(host.accept(&sum_packet(180, 3)));
        assert_eq!(host.take_drift(), Some(Drift::Ok));
    }
    assert_eq!(host.resyncs(), MAX_DRIFTS * 3);
}

#[test]
fn a_pair_that_will_not_agree_is_given_up_on() {
    let mut host = agreed(0);
    for _ in 1..MAX_DRIFTS {
        host.sum(180, 1);
        assert!(host.accept(&sum_packet(180, 2)));
        assert_eq!(host.take_drift(), Some(Drift::Resync));
    }
    host.sum(180, 1);
    assert!(host.accept(&sum_packet(180, 2)));
    assert_eq!(host.take_drift(), Some(Drift::Lost));
}

#[test]
fn a_resend_ask_is_read_once() {
    let mut host = agreed(0);
    assert!(!host.take_resend());
    assert!(host.accept(&RESEND));
    assert!(host.take_resend());
    assert!(!host.take_resend());
}

#[test]
fn a_game_file_sums_to_the_same_thing_every_time() {
    let d = tempfile::tempdir().expect("tempdir");
    let small = d.path().join("small.sfc");
    std::fs::write(&small, b"a game boy advance game").expect("write");
    let sum = rom_sum(&small).expect("the file would not sum");
    assert_eq!(sum, rom_sum(&small).expect("the second sum differed"));
    assert_eq!(sum.1, 23);
    assert_eq!(sum.0, crc32fast::hash(b"a game boy advance game"));

    let other = d.path().join("other.sfc");
    std::fs::write(&other, b"a game boy advance gamf").expect("write");
    assert_ne!(sum, rom_sum(&other).expect("the other file would not sum"));
    assert_eq!(rom_sum(&d.path().join("missing.sfc")), None);
}

#[test]
fn a_disc_image_is_summed_at_both_of_its_ends() {
    // All of a file this size, but the two ends of a disc image, which is what a card can be
    // asked for while the players wait: the two ends catch the dumps that differ.
    let d = tempfile::tempdir().expect("tempdir");
    let disc = d.path().join("game.chd");
    let part = 1 << 20;
    let mut bytes = vec![7u8; part * 5 + 3];
    std::fs::write(&disc, &bytes).expect("write");
    let sum = rom_sum(&disc).expect("the disc would not sum");
    assert_eq!(sum.1, bytes.len() as u64);

    bytes[0] = 8;
    std::fs::write(&disc, &bytes).expect("write");
    assert_ne!(
        sum,
        rom_sum(&disc).expect("the disc would not sum"),
        "a different head"
    );

    let mut bytes = vec![7u8; part * 5 + 3];
    bytes[part * 5] = 8;
    std::fs::write(&disc, &bytes).expect("write");
    assert_ne!(
        sum,
        rom_sum(&disc).expect("the disc would not sum"),
        "a different tail"
    );
}

#[test]
fn a_large_initial_handshake_and_state_transfer_does_not_trip_lost() {
    use slot::cable::{ready_packet, state_packets_at, QUIET_FRAMES, SYNC_QUIET_FRAMES};

    let mut host = Lockstep::lockstep(0);
    let mut join = Lockstep::lockstep(1);
    let h = hello("pcsx_rearmed", "r22", Some((0xabcd, 4 << 20)));
    host.arm(h.clone());
    join.arm(h.clone());

    // Simulate > QUIET_FRAMES stalls while the peer hashes a 4 MB ROM before sending hello.
    for _ in 0..QUIET_FRAMES + 40 {
        host.stall();
        join.stall();
    }
    assert!(
        !host.lost(),
        "host tripped lost during initial handshake wait"
    );
    assert!(
        !join.lost(),
        "joiner tripped lost during initial handshake wait"
    );

    assert!(host.accept(&h.encode()));
    assert!(join.accept(&h.encode()));
    assert_eq!(host.take_handshake(), Some(Handshake::Agreed));
    assert_eq!(join.take_handshake(), Some(Handshake::Agreed));
    assert_eq!(host.stalled(), 0, "hello did not reset host stall counter");
    assert_eq!(join.stalled(), 0, "hello did not reset join stall counter");

    host.prime();

    // Transfer a multi-chunk state (~300 KB, 6+ packets) with > QUIET_FRAMES total stalls.
    let state = vec![0x5au8; 300_000];
    let packets = state_packets_at(0, &state);
    assert!(packets.len() > 5);
    for p in &packets {
        for _ in 0..30 {
            host.stall();
            join.stall();
        }
        assert!(
            !host.lost(),
            "host tripped lost while joiner downloaded state"
        );
        assert!(!join.lost(), "joiner tripped lost between state chunks");
        assert!(join.accept(p));
        assert_eq!(join.stalled(), 0, "state chunk did not reset joiner quiet");
    }

    assert_eq!(join.take_state_at(), Some((Some(0), state)));
    join.prime();
    assert!(host.accept(&ready_packet()));
    assert_eq!(host.stalled(), 0, "KIND_READY did not reset host quiet");
    assert!(!host.lost());
    assert!(!join.lost());

    // Once both ends are armed, QUIET_FRAMES applies normally.
    for _ in 0..QUIET_FRAMES - 1 {
        host.stall();
    }
    assert!(!host.lost());
    host.stall();
    assert!(host.lost());

    // Unprimed lockstep only trips lost after SYNC_QUIET_FRAMES with zero wire progress.
    let mut silent = Lockstep::lockstep(1);
    for _ in 0..SYNC_QUIET_FRAMES - 1 {
        silent.stall();
    }
    assert!(!silent.lost());
    silent.stall();
    assert!(silent.lost());
}

#[test]
fn a_lockstep_joiner_never_takes_state_before_handshake_agreement() {
    use slot::cable::state_packets_at;

    let mut join = Lockstep::lockstep(1);
    join.arm(hello("snes9x", "1.63", Some((1, 2))));
    assert!(!join.agreed());

    for p in state_packets_at(0, &[1, 2, 3, 4]) {
        assert!(!join.accept(&p), "pre-handshake state packet was accepted");
    }
    assert_eq!(
        join.take_state_at(),
        None,
        "pre-handshake state was yielded before agreement"
    );

    // Even after a refused handshake, state packets must still be ignored.
    assert!(join.accept(&hello("snes9x", "1.63", Some((9, 9))).encode()));
    assert_eq!(
        join.take_handshake(),
        Some(Handshake::Refused(slot::cable::Reject::Rom))
    );
    assert!(!join.agreed());
    for p in state_packets_at(0, &[5, 6, 7, 8]) {
        assert!(!join.accept(&p));
    }
    assert_eq!(join.take_state_at(), None);
}

#[test]
fn resync_barrier_aligns_frame_and_discards_stale_pre_ack_packets() {
    use slot::cable::{resync_ack_packet, state_packets_at};

    let mut host = agreed(0);
    let mut join = agreed(1);
    host.prime();
    join.prime();

    // Advance host to frame 183 and joiner to frame 180 (out of phase).
    host.finish_resync(183);
    join.finish_resync(180);

    // Host initiates resync at frame 183 and pauses.
    let resync_packets = state_packets_at(183, b"host-state-183");
    host.begin_resync(183);
    assert!(host.resyncing());
    assert!(!host.can_sample());
    assert!(host.ready().is_none());

    // Stale pre-ack inputs, sums, and resend asks from joiner are ignored while host waits.
    assert!(!host.accept(&encode(183, A)));
    assert!(host.accept(&sum_packet(180, 0xdead)));
    assert_eq!(host.take_drift(), None);
    assert!(host.accept(&RESEND));
    assert!(!host.take_resend());

    // Joiner receives the resync state, jumps to frame 183, and sends ACK.
    for p in &resync_packets {
        assert!(join.accept(p));
    }
    assert_eq!(
        join.take_state_at(),
        Some((Some(183), b"host-state-183".to_vec()))
    );
    join.finish_resync(183);
    assert_eq!(join.frame(), 183);

    // Host receives ACK and resumes at frame 183 in exact lockstep with joiner.
    assert!(host.accept(&resync_ack_packet(183)));
    assert!(!host.resyncing());
    assert!(host.can_sample());
    assert_eq!(host.frame(), 183);

    // Exchange inputs across the DELAY window and verify port order & agreement.
    let mut seen_host = Vec::new();
    let mut seen_join = Vec::new();
    for _ in 0..DELAY + 4 {
        let a = host.sample(A);
        let b = join.sample(B);
        assert!(host.accept(&b));
        assert!(join.accept(&a));
        seen_host.push(host.ready().expect("host ready"));
        seen_join.push(join.ready().expect("join ready"));
        host.advance();
        join.advance();
    }
    assert_eq!(seen_host, seen_join);
    assert_eq!(seen_host.last(), Some(&(A, B)));
}
