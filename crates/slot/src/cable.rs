use std::collections::BTreeMap;
use std::path::Path;

use slot_retro::ButtonMask;

pub const DELAY: u64 = 3;

const PACKET: usize = 11;

const KIND_MASK: u8 = 0;
const KIND_STATE: u8 = 1;
const KIND_STATE_END: u8 = 2;
const KIND_READY: u8 = 3;
const KIND_HELLO: u8 = 4;
const KIND_REJECT: u8 = 5;
const KIND_SUM: u8 = 6;
const KIND_RESEND: u8 = 7;
const KIND_STATE_START: u8 = 8;
const KIND_RESYNC_ACK: u8 = 9;

const CHUNK: usize = 60_000;

/// Cap pre-allocation from a `KIND_STATE_START` header so a malformed peer cannot OOM the device.
const MAX_STATE_RESERVE: usize = 16 << 20;

/// The wire protocol's version, in the handshake both ends of a lockstep session make before
/// either sends a machine over: an end running another one is refused rather than played with.
pub const PROTOCOL: u8 = 2;

/// How often a lockstep pair compares a sum of the two machines' memory. Often enough to catch
/// drift in a few seconds of play, and rarely enough that walking the memory costs a Cortex-A53
/// nothing worth counting.
pub const CHECK_FRAMES: u64 = 180;

/// How many checks running may find the two machines apart before the session is given up as
/// one no resync can hold together, as two devices on different dumps of a game are.
pub const MAX_DRIFTS: u32 = 4;

/// The longest name or version the handshake carries: both ends are slot, so this is a guard
/// against a peer that is not, rather than a limit anything real reaches.
const MAX_ID: usize = 48;

/// All of a game file up to this, and its first and last `SUM_PART` of a bigger one: a disc
/// image is hundreds of megabytes, which the card cannot be asked for while two players wait.
const SUM_WHOLE: u64 = 4 << 20;
const SUM_PART: usize = 1 << 20;

pub fn encode(frame: u64, mask: ButtonMask) -> [u8; PACKET] {
    let mut out = [0u8; PACKET];
    out[0] = KIND_MASK;
    out[1..9].copy_from_slice(&frame.to_le_bytes());
    out[9..].copy_from_slice(&mask.0.to_le_bytes());
    out
}

pub fn decode(buf: &[u8]) -> Option<(u64, ButtonMask)> {
    if buf.len() != PACKET || buf[0] != KIND_MASK {
        return None;
    }
    let frame = u64::from_le_bytes(buf[1..9].try_into().ok()?);
    let mask = u16::from_le_bytes(buf[9..].try_into().ok()?);
    Some((frame, ButtonMask(mask)))
}

pub fn ready_packet() -> [u8; 1] {
    [KIND_READY]
}

pub fn state_packets(state: &[u8]) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = state
        .chunks(CHUNK)
        .map(|c| {
            let mut p = Vec::with_capacity(c.len() + 1);
            p.push(KIND_STATE);
            p.extend_from_slice(c);
            p
        })
        .collect();
    match out.last_mut() {
        Some(last) => last[0] = KIND_STATE_END,
        None => out.push(vec![KIND_STATE_END]),
    }
    out
}

/// Puts `state` on the wire preceded by a header naming the exact `frame` it was taken at, so a
/// lockstep joiner aligns its cable counter and input queues with the host's machine.
pub fn state_packets_at(frame: u64, state: &[u8]) -> Vec<Vec<u8>> {
    let mut header = Vec::with_capacity(13);
    header.push(KIND_STATE_START);
    header.extend_from_slice(&frame.to_le_bytes());
    header.extend_from_slice(&(state.len().min(u32::MAX as usize) as u32).to_le_bytes());
    let mut out = Vec::with_capacity(state.len() / CHUNK + 2);
    out.push(header);
    out.extend(state_packets(state));
    out
}

/// Tells the host the joiner has restored the state for `frame` and re-seeded its queues to
/// resume stepping from `frame` in lockstep.
pub fn resync_ack_packet(frame: u64) -> [u8; 9] {
    let mut out = [0u8; 9];
    out[0] = KIND_RESYNC_ACK;
    out[1..9].copy_from_slice(&frame.to_le_bytes());
    out
}

/// A game file's length and a CRC32 of its bytes, for a netplay peer to check it is the same
/// game. Short files are read whole; a disc image is read at its two ends, which is what
/// catches the dumps that differ. None for a file that cannot be read, which only matches
/// another end that could not read its own.
pub fn rom_sum(rom: &Path) -> Option<(u32, u64)> {
    use std::io::{Read, Seek, SeekFrom};

    let mut file = std::fs::File::open(rom).ok()?;
    let len = file.metadata().ok()?.len();
    let whole = len <= SUM_WHOLE;
    let mut hasher = crc32fast::Hasher::new();
    let mut head = vec![0u8; if whole { len as usize } else { SUM_PART }];
    file.read_exact(&mut head).ok()?;
    hasher.update(&head);
    if !whole {
        file.seek(SeekFrom::Start(len - SUM_PART as u64)).ok()?;
        let mut tail = vec![0u8; SUM_PART];
        file.read_exact(&mut tail).ok()?;
        hasher.update(&tail);
    }
    Some((hasher.finalize(), len))
}

/// What both ends of a lockstep session must have in common before either sends a machine:
/// the same wire protocol, the same core and version of it, and the same game.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Hello {
    pub protocol: u8,
    /// What the core calls itself, and its version.
    pub core: String,
    pub version: String,
    /// The game file, as `rom_sum` reads it.
    pub rom: Option<(u32, u64)>,
}

impl Hello {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(PACKET + self.core.len() + self.version.len());
        out.push(KIND_HELLO);
        out.push(self.protocol);
        for part in [&self.core, &self.version] {
            let part = &part.as_bytes()[..part.len().min(MAX_ID)];
            out.extend_from_slice(&(part.len() as u16).to_le_bytes());
            out.extend_from_slice(part);
        }
        match self.rom {
            Some((sum, bytes)) => {
                out.push(1);
                out.extend_from_slice(&sum.to_le_bytes());
                out.extend_from_slice(&bytes.to_le_bytes());
            }
            None => out.push(0),
        }
        out
    }

    pub fn decode(buf: &[u8]) -> Option<Hello> {
        if buf.first() != Some(&KIND_HELLO) {
            return None;
        }
        let mut rest = &buf[1..];
        let protocol = *rest.first()?;
        rest = &rest[1..];
        let mut parts = Vec::with_capacity(2);
        for _ in 0..2 {
            let len = u16::from_le_bytes(rest.get(..2)?.try_into().ok()?) as usize;
            let bytes = rest.get(2..2 + len)?;
            parts.push(String::from_utf8(bytes.to_vec()).ok()?);
            rest = rest.get(2 + len..)?;
        }
        let rom = match rest.first()? {
            0 => None,
            1 => {
                let sum = u32::from_le_bytes(rest.get(1..5)?.try_into().ok()?);
                let bytes = u64::from_le_bytes(rest.get(5..13)?.try_into().ok()?);
                Some((sum, bytes))
            }
            _ => return None,
        };
        let mut parts = parts.into_iter();
        Some(Hello {
            protocol,
            core: parts.next()?,
            version: parts.next()?,
            rom,
        })
    }
}

/// Why a session was refused before it started, or given up once it had.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Reject {
    /// The two ends speak different versions of the wire protocol.
    Protocol,
    /// They run different cores, or different versions of one.
    Core,
    /// They play different games.
    Rom,
    /// The host's machine would not go into this end's core.
    State,
    /// The two machines drifted apart too many checks running to be held together.
    Drift,
}

impl Reject {
    pub fn code(self) -> u8 {
        match self {
            Reject::Protocol => 1,
            Reject::Core => 2,
            Reject::Rom => 3,
            Reject::State => 4,
            Reject::Drift => 5,
        }
    }

    pub fn from_code(code: u8) -> Reject {
        match code {
            2 => Reject::Core,
            3 => Reject::Rom,
            4 => Reject::State,
            5 => Reject::Drift,
            _ => Reject::Protocol,
        }
    }
}

pub fn reject_packet(reject: Reject) -> [u8; 2] {
    [KIND_REJECT, reject.code()]
}

/// What this end's handshake came to, once either end has said.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Handshake {
    /// Both ends run the same core on the same game, so the host may send its machine.
    Agreed,
    /// They do not, and the session must not start.
    Refused(Reject),
}

/// Compares two ends' handshakes, None when they can play together.
pub fn compare(mine: &Hello, theirs: &Hello) -> Option<Reject> {
    if mine.protocol != theirs.protocol {
        return Some(Reject::Protocol);
    }
    if mine.core != theirs.core || mine.version != theirs.version {
        return Some(Reject::Core);
    }
    if mine.rom != theirs.rom {
        return Some(Reject::Rom);
    }
    None
}

/// This end's sum of its machine at `frame`, for the peer to compare with its own.
pub fn sum_packet(frame: u64, sum: u32) -> [u8; 13] {
    let mut out = [0u8; 13];
    out[0] = KIND_SUM;
    out[1..9].copy_from_slice(&frame.to_le_bytes());
    out[9..].copy_from_slice(&sum.to_le_bytes());
    out
}

pub const RESEND: [u8; 1] = [KIND_RESEND];

/// What a desync check came to, once both ends' sums are in.
#[derive(Copy, Clone, PartialEq, Eq, Debug)]
pub enum Drift {
    /// The two machines are the same.
    Ok,
    /// They have drifted apart: the host must put its machine on the wire again, and the joiner
    /// ask it to. Counted as a resync.
    Resync,
    /// They have drifted apart too many checks running, which no resync can put right.
    Lost,
}

pub struct Cable {
    player: u8,
    frame: u64,
    local: BTreeMap<u64, ButtonMask>,
    remote: BTreeMap<u64, ButtonMask>,
    stalled: u32,
    primed: bool,
    incoming: Vec<u8>,
    /// The frame carried in `KIND_STATE_START` for the state currently arriving or ready.
    incoming_frame: Option<u64>,
    /// True between `KIND_STATE_START` / first `KIND_STATE` and `KIND_STATE_END`.
    receiving_state: bool,
    complete: bool,
    peer_ready: bool,
    /// Whether this session is two copies of one core stepped together rather than a core that
    /// runs both machines itself. Only such a session has a handshake, memory checks and a
    /// second pad of its own.
    lockstep: bool,
    /// Whether the lockstep handshake agreed on protocol, core, version, and game.
    agreed: bool,
    /// This end's handshake, before the peer's arrives; None where the core links itself.
    hello: Option<Hello>,
    /// What the handshake came to, for the emu thread to act on.
    handshake: Option<Handshake>,
    /// This end's and the peer's last sums of their machines, compared when both are in.
    mine_sum: Option<(u64, u32)>,
    theirs_sum: Option<(u64, u32)>,
    /// What the last comparison came to, for the emu thread to take.
    drift: Option<Drift>,
    /// Whether the peer has asked for the host's machine again.
    resend: bool,
    /// Set on the host while waiting for the joiner's `KIND_RESYNC_ACK(frame)` after sending a
    /// resync state; stepping and input sampling pause and stale peer packets are discarded.
    resync_wait: Option<u64>,
    /// Checks made, resyncs asked for and how many checks running have found the two machines
    /// apart, for the log line that says how a session is holding together.
    checks: u32,
    resyncs: u32,
    drifts: u32,
}

impl Cable {
    pub fn new(player: u8) -> Self {
        Self::for_play(player, false)
    }

    /// A cable for a session of two copies of one core, which has to agree with its peer on the
    /// core and the game before a machine crosses the wire, and checks the two machines against
    /// each other as it runs.
    pub fn lockstep(player: u8) -> Self {
        Self::for_play(player, true)
    }

    fn for_play(player: u8, lockstep: bool) -> Self {
        let idle = ButtonMask::default();
        let seed: BTreeMap<u64, ButtonMask> = (0..DELAY).map(|f| (f, idle)).collect();
        Cable {
            player,
            frame: 0,
            local: seed.clone(),
            remote: seed,
            stalled: 0,
            // A lockstep session's host waits for the handshake before it runs anything: the
            // machine it sends is the one the joiner is to carry on from, so it must be the
            // machine at frame zero, and the joiner walks the delay's first frames like the host
            // does rather than over a machine that has already walked them.
            primed: player == 0 && !lockstep,
            incoming: Vec::new(),
            incoming_frame: None,
            receiving_state: false,
            complete: false,
            peer_ready: player != 0,
            lockstep,
            agreed: false,
            hello: None,
            handshake: None,
            mine_sum: None,
            theirs_sum: None,
            drift: None,
            resend: false,
            resync_wait: None,
            checks: 0,
            resyncs: 0,
            drifts: 0,
        }
    }

    pub fn lockstep_session(&self) -> bool {
        self.lockstep
    }

    pub fn agreed(&self) -> bool {
        self.agreed
    }

    pub fn resyncing(&self) -> bool {
        self.resync_wait.is_some()
    }

    /// Whether a control event (handshake, drift verdict, or completed state) is ready for the
    /// emulator loop to act on without waiting out a frame budget.
    pub fn has_control(&self) -> bool {
        self.handshake.is_some()
            || self.drift.is_some()
            || (self.complete && (!self.lockstep || self.agreed))
    }

    /// Whether this end should stamp and transmit its local input for `frame + DELAY`.
    pub fn can_sample(&self) -> bool {
        self.primed && self.resync_wait.is_none() && !self.receiving_state && !self.complete
    }

    pub fn checks(&self) -> u32 {
        self.checks
    }

    pub fn resyncs(&self) -> u32 {
        self.resyncs
    }

    /// Sets the handshake this end will compare the peer's with. The packet itself is sent by
    /// the caller, which holds the wire.
    pub fn arm(&mut self, hello: Hello) {
        self.hello = Some(hello);
    }

    /// What the handshake came to, once either end has said; None until then.
    pub fn take_handshake(&mut self) -> Option<Handshake> {
        self.handshake.take()
    }

    /// Whether the peer has asked for this end's machine again since last asked.
    pub fn take_resend(&mut self) -> bool {
        std::mem::take(&mut self.resend)
    }

    /// This end's sum of its machine at `frame`, which the peer compares with its own.
    pub fn sum(&mut self, frame: u64, sum: u32) {
        self.checks += 1;
        self.mine_sum = Some((frame, sum));
        self.settle();
    }

    /// What the last desync check came to, if both ends' sums were in for the same frame.
    pub fn take_drift(&mut self) -> Option<Drift> {
        self.drift.take()
    }

    /// Compares the two ends' sums once they are both in for the same frame.
    fn settle(&mut self) {
        let (Some((frame, mine)), Some((theirs, their_sum))) = (self.mine_sum, self.theirs_sum)
        else {
            return;
        };
        if frame != theirs {
            return;
        }
        self.mine_sum = None;
        self.theirs_sum = None;
        if mine == their_sum {
            self.drifts = 0;
            self.drift = Some(Drift::Ok);
            return;
        }
        self.drifts += 1;
        self.resyncs += 1;
        self.drift = Some(match self.drifts >= MAX_DRIFTS {
            true => Drift::Lost,
            false => Drift::Resync,
        });
    }

    /// Pauses the host at `frame` after putting a resync state on the wire. Stale masks and
    /// sums sent by the joiner before it restores `frame` are ignored until `KIND_RESYNC_ACK`.
    pub fn begin_resync(&mut self, frame: u64) {
        self.frame = frame;
        self.local.clear();
        self.remote.clear();
        self.mine_sum = None;
        self.theirs_sum = None;
        self.resend = false;
        self.resync_wait = Some(frame);
        self.stalled = 0;
    }

    /// Aligns both queues to `frame` with fresh `DELAY` idle seeds, resuming lockstep cleanly
    /// without any pre-resync masks or checksums leaking across the boundary.
    pub fn finish_resync(&mut self, frame: u64) {
        let idle = ButtonMask::default();
        let seed: BTreeMap<u64, ButtonMask> = (frame..frame + DELAY).map(|f| (f, idle)).collect();
        self.frame = frame;
        self.local = seed.clone();
        self.remote = seed;
        self.mine_sum = None;
        self.theirs_sum = None;
        self.drift = None;
        self.resend = false;
        self.resync_wait = None;
        self.stalled = 0;
        self.primed = true;
    }

    pub fn primed(&self) -> bool {
        self.primed
    }

    pub fn armed(&self) -> bool {
        self.primed && self.peer_ready
    }

    /// Takes a completed state along with the frame carried in `KIND_STATE_START` (if any).
    /// In lockstep mode, never yields a state until the handshake has agreed.
    pub fn take_state_at(&mut self) -> Option<(Option<u64>, Vec<u8>)> {
        if !self.complete || (self.lockstep && !self.agreed) {
            return None;
        }
        self.complete = false;
        let frame = self.incoming_frame.take();
        Some((frame, std::mem::take(&mut self.incoming)))
    }

    pub fn take_state(&mut self) -> Option<Vec<u8>> {
        self.take_state_at().map(|(_, state)| state)
    }

    pub fn prime(&mut self) {
        self.primed = true;
        self.stalled = 0;
    }

    pub fn player(&self) -> u8 {
        self.player
    }

    pub fn frame(&self) -> u64 {
        self.frame
    }

    pub fn stalled(&self) -> u32 {
        self.stalled
    }

    /// Whether the peer has gone silent past the grace window for the current phase.
    /// Handshake, initial state transfer, and resync allow `SYNC_QUIET_FRAMES` so multi-megabyte
    /// transfers (e.g. PlayStation / Sega CD) do not trip `link_lost`.
    pub fn lost(&self) -> bool {
        let limit = if !self.primed
            || self.receiving_state
            || self.complete
            || self.resync_wait.is_some()
            || (self.lockstep && !self.peer_ready)
        {
            SYNC_QUIET_FRAMES
        } else {
            QUIET_FRAMES
        };
        self.stalled >= limit
    }

    pub fn sample(&mut self, mask: ButtonMask) -> [u8; PACKET] {
        let frame = self.frame + DELAY;
        let mask = *self.local.entry(frame).or_insert(mask);
        encode(frame, mask)
    }

    pub fn accept(&mut self, buf: &[u8]) -> bool {
        match buf.first() {
            Some(&KIND_READY) => {
                self.peer_ready = true;
                self.stalled = 0;
                return true;
            }
            Some(&KIND_STATE_START) => {
                if self.lockstep && !self.agreed {
                    return false;
                }
                let Some(frame) = buf.get(1..9).and_then(|b| b.try_into().ok()) else {
                    return false;
                };
                let Some(len) = buf.get(9..13).and_then(|b| b.try_into().ok()) else {
                    return false;
                };
                let frame = u64::from_le_bytes(frame);
                let len = u32::from_le_bytes(len) as usize;
                self.incoming.clear();
                self.incoming.reserve(len.min(MAX_STATE_RESERVE));
                self.incoming_frame = Some(frame);
                self.receiving_state = true;
                self.complete = false;
                self.stalled = 0;
                return true;
            }
            Some(&KIND_STATE) => {
                if self.lockstep && !self.agreed {
                    return false;
                }
                self.incoming.extend_from_slice(&buf[1..]);
                self.receiving_state = true;
                self.stalled = 0;
                return true;
            }
            Some(&KIND_STATE_END) => {
                if self.lockstep && !self.agreed {
                    return false;
                }
                self.incoming.extend_from_slice(&buf[1..]);
                self.receiving_state = false;
                self.complete = true;
                self.stalled = 0;
                return true;
            }
            Some(&KIND_RESYNC_ACK) => {
                let Some(frame) = buf.get(1..9).and_then(|b| b.try_into().ok()) else {
                    return false;
                };
                let frame = u64::from_le_bytes(frame);
                if self.resync_wait == Some(frame) {
                    self.finish_resync(frame);
                }
                return true;
            }
            Some(&KIND_HELLO) => {
                self.stalled = 0;
                // A peer this end has no handshake of its own for is one whose session is not
                // this one — its core links itself, or it runs another game a whole system away
                // — and cannot be played with.
                let verdict = match (Hello::decode(buf), self.hello.as_ref()) {
                    (Some(theirs), Some(mine)) => match compare(mine, &theirs) {
                        None => {
                            self.agreed = true;
                            Handshake::Agreed
                        }
                        Some(reject) => Handshake::Refused(reject),
                    },
                    _ => Handshake::Refused(Reject::Protocol),
                };
                self.handshake = Some(verdict);
                return true;
            }
            Some(&KIND_REJECT) => {
                let code = *buf.get(1).unwrap_or(&0);
                self.handshake = Some(Handshake::Refused(Reject::from_code(code)));
                return true;
            }
            Some(&KIND_SUM) => {
                if self.resync_wait.is_some() {
                    return true;
                }
                let Some(frame) = buf.get(1..9).and_then(|b| b.try_into().ok()) else {
                    return false;
                };
                let Some(sum) = buf.get(9..13).and_then(|b| b.try_into().ok()) else {
                    return false;
                };
                self.theirs_sum = Some((u64::from_le_bytes(frame), u32::from_le_bytes(sum)));
                self.settle();
                return true;
            }
            Some(&KIND_RESEND) => {
                if self.resync_wait.is_none() {
                    self.resend = true;
                }
                return true;
            }
            _ => {}
        }
        if self.resync_wait.is_some() {
            return false;
        }
        let Some((frame, mask)) = decode(buf) else {
            return false;
        };
        if frame < self.frame {
            return false;
        }
        self.remote.insert(frame, mask);
        true
    }

    pub fn ready(&self) -> Option<(ButtonMask, ButtonMask)> {
        if !self.primed || self.resync_wait.is_some() || self.receiving_state || self.complete {
            return None;
        }
        let mine = *self.local.get(&self.frame)?;
        let theirs = *self.remote.get(&self.frame)?;
        match self.player {
            0 => Some((mine, theirs)),
            _ => Some((theirs, mine)),
        }
    }

    pub fn advance(&mut self) {
        self.local.remove(&self.frame);
        self.remote.remove(&self.frame);
        self.frame += 1;
        self.stalled = 0;
    }

    pub fn stall(&mut self) {
        self.stalled = self.stalled.saturating_add(1);
    }
}

pub const QUIET_FRAMES: u32 = 60;

/// Grace window (~10 s at 60 Hz) during initial handshake, large state transfers, and resync.
pub const SYNC_QUIET_FRAMES: u32 = 600;
