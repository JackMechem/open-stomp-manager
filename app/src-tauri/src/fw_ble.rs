//! The custom firmware over Bluetooth (v48): the pedal's Bluetooth module advertises as "Open Stomp", a BLE-MIDI
//! device, and the USB serial channel's byte stream is tunnelled through it in SysEx (open-stomp-firmware:
//! firmware/drivers/ble.c, "The tunnel"):
//!
//! * `F0 7D 4F 53 04 <packed> F7`, host → pedal: bytes, 7-bit packed (each group: a byte holding the high bits, bit k
//!   for the group's byte k, then up to 7 bytes with their top bit cleared). They go into the same line and upload
//!   readers as USB, so commands are text lines and upload data is raw. The pedal gathers a frame in 320 bytes counted
//!   from after F0, so a frame carries at most [`FRAME_RAW`] bytes.
//! * `F0 7D 4F 53 06 <seq> <text> <a> <b> F7`, pedal → host (v50): a piece of what USB would have sent (replies, the
//!   status line, `ev`), numbered 0..127 from each connection, with a Fletcher checksum ([`fletcher`]) over seq and
//!   text. The link loses some (1–5 in 150 over BlueZ, at any pace), so [`Sequencer`] takes them in order and asks for
//!   the rest again: `F0 7D 4F 53 07 <seq> F7`, host → pedal, "send again from seq" (the pedal keeps its last 64).
//!   `F0 7D 4F 53 08 <seq> F7`, pedal → host: "not kept any more, carry on from seq": that text is lost.
//!   Before v50: `F0 7D 4F 53 02 <text> F7`, unnumbered; still taken.
//!   Build 133: `F0 7D 4F 53 0B <seq> F7`, host → pedal, "send just that one again" ([`Picker`]): frames after a gap
//!   are kept, and only the missing ones asked for. The pedal says it takes 0B in its sync answer (below).
//! * Build 135: `F0 7D 4F 53 0C <seq> <packed> <a> <b> F7`, host → pedal: as 04, numbered from 0 after each sync and
//!   checked (Fletcher sums over seq and the packed bytes, as 06). The pedal takes each once, in order, and answers
//!   `F0 7D 4F 53 0D <seq> F7`; one not answered in [`RESEND_OUT`] goes again with those after it. A damaged command
//!   (a UART error, the link) no longer arrives as another command, and a lost one isn't left unanswered.
//! * Build 136: the pedal's control messages (05, 08, 0A, 0D) end in a check byte before F7 ([`ctl_check`]), and its
//!   sync answer's flags say so (bit 2). The link loses ~20-byte BLE packets, so a message can arrive spliced to the
//!   end of another (seen: `F0 7D 4F 53 0A 25 2E 39 F7`); [`whole`] drops one whose length or check is wrong.
//! * Build 137: the "damage" was the pedal's Bluetooth module: it sends ~1.3-1.8 KB/s over the air, takes more from
//!   the pedal, and past ~1 KB waiting it overwrites packets not yet sent (a sync answer came with text from 15
//!   frames later). The host's sync says it confirms frames (`09 01`), the answer's flags say the pedal holds back
//!   (bit 3), and the host then confirms what it has taken (`0E <the next seq>`, [`CONFIRM_EVERY`] frames or
//!   [`CONFIRM_LATE`]); the pedal keeps at most 6 frames unconfirmed. Older pedals ignore the 01.
//! * `F0 7D 4F 53 09 F7`, host → pedal (v50b): sync, also opening the tunnel. The pedal answers
//!   `F0 7D 4F 53 0A <seq> [flags] F7` (flags: bit 0, 0B taken, build 133; bit 1, 0C taken, build 135) behind
//!   everything already queued: seq is its next numbered frame, and any numbered frame
//!   before the answer is older (from before this connection: the pedal only starts again at 0 when the module reports
//!   a new connection, which a quick reconnect doesn't always do). [`TunnelPort::start`] syncs; a pedal that never
//!   answers (v48, v49) gets the old unnumbered handling.
//! * `F0 7D 4F 53 05 <lo> <mid> <hi> F7`, pedal → host: a credit, the count of tunnel bytes the pedal has taken
//!   (7 bits each, low first, wrapping at 2^21), sent every 256 bytes taken. The module's BLE side is faster than its
//!   115200-baud serial link to the pedal (~11 KB/s), so the host keeps what it sent minus that count under
//!   [`WINDOW`] ([`Pacer`]); an upload is paced by it.
//!
//! The status line comes once a second over Bluetooth (USB: 5 a second), and only once the host has sent a frame since
//! connecting, so [`TunnelPort::start`] sends an empty one at once.
//!
//! [`TunnelPort`] is a [`Port`] over any [`Midi`] link: the library's BLE-MIDI link ([`Central`], also used by the
//! hub's engine for stock pedals, with its Linux fallback through BlueZ's MIDI port), or a fake pedal in the tests.

use std::collections::VecDeque;
use std::io::{Error, ErrorKind, Read, Write};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use open_stomp::ble::{Ble, Event};
use open_stomp::{BLE_PORT_SUFFIX, is_stomp_port};

use crate::fw::Port;

type Io<T> = std::io::Result<T>;

/// The name the custom firmware's Bluetooth module advertises.
pub const NAME: &str = "Open Stomp";
/// F0, the non-commercial manufacturer ID, "OS".
const HEADER: [u8; 4] = [0xF0, 0x7D, b'O', b'S'];
const TO_PEDAL: u8 = 0x04;
const TEXT: u8 = 0x02;
const CREDIT: u8 = 0x05;
const NUMBERED: u8 = 0x06;
const AGAIN: u8 = 0x07;
const GONE: u8 = 0x08;
const SYNC: u8 = 0x09;
/// Build 137: frames taken, as the next seq expected (the pedal keeps at most 6 unconfirmed on the way).
const CONFIRM: u8 = 0x0E;
/// Confirm after this many frames, or once the last one taken has waited [`CONFIRM_LATE`].
const CONFIRM_EVERY: u8 = 3;
const CONFIRM_LATE: Duration = Duration::from_millis(20);
/// A confirmation the link lost leaves the pedal waiting (it holds back what's past 6, and sends on only after 1 s):
/// with nothing new since, the last one goes again this often, up to [`CONFIRM_REPEATS`] times (seen: 25 one-second
/// waits in 200 commands without it).
const CONFIRM_AGAIN: Duration = Duration::from_millis(150);
const CONFIRM_REPEATS: u8 = 3;
const SYNCED: u8 = 0x0A;
const JUST: u8 = 0x0B;
const CHECKED: u8 = 0x0C;
const TAKEN: u8 = 0x0D;
/// A checked frame not answered (0D) in this long: it and those after it go again.
const RESEND_OUT: Duration = Duration::from_millis(1200);
/// Nothing at all from the pedal for this long: the link is taken as lost, and connected again (the pedal sends a
/// status line at least once a second; a link BlueZ left hanging, e.g. after the computer's Bluetooth was switched off
/// and on, never said it dropped, and the Manager waited for ever).
const QUIET_LOST: Duration = Duration::from_secs(15);
/// Checked frames not yet answered, at most (seq numbers wrap at 128; the pedal drops one ahead of a gap).
const UNANSWERED_MAX: usize = 32;
/// How long to wait for the answer to a sync, and how many syncs to send before taking the pedal for one without.
const SYNC_WAIT: Duration = Duration::from_secs(2);
const SYNC_TRIES: u32 = 5;
/// Raw bytes per host → pedal frame: 36 groups of 8 packed bytes (288) plus the 4 header bytes fill 292 of the
/// pedal's 320.
pub const FRAME_RAW: usize = 252;
/// Bytes sent and not yet taken by the pedal, at most.
pub const WINDOW: u64 = 1024;
/// Credits count modulo this.
const WRAP: u32 = 1 << 21;
/// How long a write waits for room before giving the caller a `TimedOut` (it tries again).
const WRITE_WAIT: Duration = Duration::from_millis(50);
/// How long a read waits for bytes (as the serial port's timeout).
const READ_WAIT: Duration = Duration::from_millis(20);
/// No credit for this long while the window is full: one was lost (the pedal drops a message when its send ring stays
/// full for 50 ms), so take everything sent as taken rather than stall (the pedal gives up an upload after 3 s).
const STALL: Duration = Duration::from_secs(2);

/// Whether an advertised BLE-MIDI name (or BlueZ's MIDI port for it, `"Open Stomp:Open Stomp Bluetooth"`) is a pedal
/// running the custom firmware. The stock engine's names (JME / SORAN / STOMPBOX) are never taken.
pub fn is_open_stomp(name: &str) -> bool {
    name.trim().to_ascii_lowercase().starts_with(&NAME.to_ascii_lowercase()) && !is_stomp_port(name)
}

/// 7-bit pack: per group of up to 7 bytes, a byte of their top bits (bit k: byte k), then the bytes without it.
pub fn pack(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len() + raw.len().div_ceil(7));
    for group in raw.chunks(7) {
        out.push(group.iter().enumerate().fold(0u8, |hi, (k, b)| hi | (b >> 7) << k));
        out.extend(group.iter().map(|b| b & 0x7F));
    }
    out
}

/// The pedal's side of [`pack`] (ble.c `frame_in`), for the tests' fake pedal.
#[cfg(test)]
pub fn unpack(packed: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(packed.len());
    for group in packed.chunks(8) {
        let hi = group[0];
        out.extend(group[1..].iter().enumerate().map(|(k, b)| b | (hi >> k & 1) << 7));
    }
    out
}

/// One host → pedal frame (`raw`: at most [`FRAME_RAW`] bytes; none: a frame that only marks the host as present).
pub fn frame(raw: &[u8]) -> Vec<u8> {
    debug_assert!(raw.len() <= FRAME_RAW);
    let mut m = HEADER.to_vec();
    m.push(TO_PEDAL);
    m.extend(pack(raw));
    m.push(0xF7);
    m
}

/// `raw` as frames of at most [`FRAME_RAW`] bytes each ([`TunnelPort`] sends one per write).
#[cfg(test)]
pub fn frames(raw: &[u8]) -> Vec<Vec<u8>> {
    raw.chunks(FRAME_RAW).map(frame).collect()
}

/// A host → pedal control frame (07: send again from `seq`).
fn control(kind: u8, seq: u8) -> Vec<u8> {
    let mut m = HEADER.to_vec();
    m.extend([kind, seq & 0x7F, 0xF7]);
    m
}

/// A checked, numbered host → pedal frame (0C, build 135).
pub fn checked_frame(seq: u8, raw: &[u8]) -> Vec<u8> {
    debug_assert!(raw.len() <= FRAME_RAW);
    let packed = pack(raw);
    let (a, b) = fletcher(std::iter::once(seq & 0x7F).chain(packed.iter().copied()));
    let mut m = HEADER.to_vec();
    m.extend([CHECKED, seq & 0x7F]);
    m.extend(packed);
    m.extend([a, b, 0xF7]);
    m
}

/// Build 136: a control message's check byte: Fletcher's second sum over its type and payload.
pub fn ctl_check(kind: u8, payload: &[u8]) -> u8 {
    fletcher(std::iter::once(kind).chain(payload.iter().copied())).1
}

/// Whether a message from the pedal is whole, as far as can be told: a control message with `checked` (the pedal's
/// sync answer said so, build 136) has its exact length and a right check byte; without, at least its payload. A sync
/// answer is either a pedal's before build 133 (`0A <seq>`) or checked (`0A <seq> <flags> <check>`): builds 133-135
/// (`0A <seq> <flags>`, never released) aren't taken. Other messages: as before.
pub fn whole(sysex: &[u8], checked: bool) -> bool {
    let Some(body) = sysex.strip_prefix(&HEADER).and_then(|b| b.strip_suffix(&[0xF7])) else { return true };
    let Some((&kind, p)) = body.split_first() else { return true };
    let n = match kind {
        SYNCED => return p.len() == 1 || (p.len() == 3 && ctl_check(kind, &p[..2]) == p[2]),
        CREDIT => 3,
        GONE | TAKEN => 1,
        _ => return true,
    };
    if checked { p.len() == n + 1 && ctl_check(kind, &p[..n]) == p[n] } else { p.len() >= n }
}

/// The pedal's checksum of a numbered frame: Fletcher sums mod 127 over seq and the text.
pub fn fletcher(bytes: impl IntoIterator<Item = u8>) -> (u8, u8) {
    let (mut a, mut b) = (0u32, 0u32);
    for x in bytes {
        a = (a + u32::from(x)) % 127;
        b = (b + a) % 127;
    }
    (a as u8, b as u8)
}

/// How often the activity log gets a summary of the link.
const STATS_EVERY: Duration = Duration::from_secs(10);

/// The link's counts since `since`, for the activity log.
struct LinkStats {
    since: Instant,
    frames: u32,
    bytes: usize,
    damaged: u32,
    asked_one: u32,
    asked_from: u32,
    /// Command frames (0C) sent again.
    resent_out: u32,
    /// Control messages dropped as damaged (build 136).
    bad_ctl: u32,
}

impl LinkStats {
    fn new() -> LinkStats {
        LinkStats { since: Instant::now(), frames: 0, bytes: 0, damaged: 0, asked_one: 0, asked_from: 0, resent_out: 0, bad_ctl: 0 }
    }

    fn summary(&self, held: usize) -> Option<String> {
        if self.frames == 0 {
            return None;
        }
        let secs = self.since.elapsed().as_secs_f64().max(0.001);
        let mut s = format!(
            "{} frames from the pedal in {:.0} s ({:.0} bytes/s), {} damaged",
            self.frames,
            secs,
            self.bytes as f64 / secs,
            self.damaged
        );
        if self.asked_one + self.asked_from > 0 {
            s += &format!(", asked again {}×", self.asked_one + self.asked_from);
        }
        if held > 0 {
            s += &format!(", {held} waiting for a missing one");
        }
        if self.resent_out > 0 {
            s += &format!(", {} command frames sent again", self.resent_out);
        }
        if self.bad_ctl > 0 {
            s += &format!(", {} damaged control messages dropped", self.bad_ctl);
        }
        Some(s)
    }
}

/// What a tunnel SysEx (whole, F0 … F7) from the pedal says.
#[derive(Debug, PartialEq)]
pub enum Inbound<'a> {
    /// Unnumbered text (before v50).
    Text(&'a [u8]),
    Credit(u32),
    /// v50: text numbered `seq`; `ok`: its checksum matches.
    Numbered { seq: u8, text: &'a [u8], ok: bool },
    /// v50: what was asked for again is gone: the pedal carries on from `seq`.
    Gone(u8),
    /// v50b: the answer to a sync: the next numbered frame is `seq`; `picks`: the pedal takes 0B (build 133);
    /// `checks`: it takes 0C (build 135).
    Synced { seq: u8, picks: bool, checks: bool, controls: bool, windows: bool },
    /// Build 135: the checked frame `seq` (0C) was taken.
    Taken(u8),
}

pub fn parse(sysex: &[u8]) -> Option<Inbound<'_>> {
    let body = sysex.strip_prefix(&HEADER)?.strip_suffix(&[0xF7])?;
    match body.split_first()? {
        (&TEXT, text) => Some(Inbound::Text(text)),
        (&CREDIT, [lo, mid, hi, ..]) => Some(Inbound::Credit(u32::from(lo & 0x7F) | u32::from(mid & 0x7F) << 7 | u32::from(hi & 0x7F) << 14)),
        (&NUMBERED, [seq, text @ .., a, b]) => {
            let ok = fletcher(std::iter::once(*seq).chain(text.iter().copied())) == (*a, *b);
            Some(Inbound::Numbered { seq: seq & 0x7F, text, ok })
        }
        (&GONE, [seq, ..]) => Some(Inbound::Gone(seq & 0x7F)),
        (&SYNCED, [seq, rest @ ..]) => {
            let flags = rest.first().copied().unwrap_or(0);
            Some(Inbound::Synced {
                seq: seq & 0x7F,
                picks: flags & 1 != 0,
                checks: flags & 2 != 0,
                controls: flags & 4 != 0,
                windows: flags & 8 != 0,
            })
        }
        (&TAKEN, [seq, ..]) => Some(Inbound::Taken(seq & 0x7F)),
        _ => None,
    }
}

/// Puts the pedal's numbered frames back in order (v50). Frames are taken from `expected` on, one at a time; a damaged
/// frame or one ahead of it means some were lost, so the host asks for them again (07 `expected`) and drops everything
/// until `expected` comes. One behind is a copy (frames already queued at the pedal still come after an 07): dropped.
///
/// When to ask: at once for a new gap. Again for the same one when the stream starts over (a frame that doesn't follow
/// the one before: the resend began, and its first frame was lost too; once per resend, so it can't flood); for a
/// damaged frame, at most every [`ASK_GAP`]; when nothing has come for [`ASK_QUIET`] since asking; and every
/// [`ASK_ANYWAY`] while still waiting. (Not on every frame ahead: the pedal sends up to seconds of frames queued before
/// it saw the 07, and each 07 sends everything from `expected` again.)
#[derive(Debug)]
pub struct Sequencer {
    /// Where the numbering stands is known (a sync's answer, an 08); else the first good frame says.
    started: bool,
    expected: u8,
    /// The last 07: for which seq, when.
    asked: Option<(u8, Instant)>,
    /// The seq of the last good frame (to see the stream start over).
    last: Option<u8>,
    last_frame: Option<Instant>,
    /// Only copies have come since then.
    copies_since: Option<Instant>,
}

const ASK_GAP: Duration = Duration::from_millis(300);
const ASK_QUIET: Duration = Duration::from_secs(1);
const ASK_ANYWAY: Duration = Duration::from_secs(3);
/// Only copies for this long: ask (the pedal is further ahead than half the numbers).
const COPIES_ONLY: Duration = Duration::from_secs(2);

impl Default for Sequencer {
    /// Numbering not known: the first good frame sets it (a pedal that doesn't sync, v50).
    fn default() -> Sequencer {
        Sequencer { started: false, expected: 0, asked: None, last: None, last_frame: None, copies_since: None }
    }
}

impl Sequencer {
    /// The next frame is `seq`.
    pub fn at(seq: u8) -> Sequencer {
        Sequencer { started: true, expected: seq & 0x7F, ..Sequencer::default() }
    }

    fn ask(&mut self, now: Instant) -> u8 {
        self.asked = Some((self.expected, now));
        self.expected
    }

    /// A numbered frame: whether to take its text, and a seq to ask for again.
    pub fn frame(&mut self, seq: u8, ok: bool, now: Instant) -> (bool, Option<u8>) {
        if !self.started {
            if !ok {
                return (false, None);
            }
            (self.started, self.expected) = (true, seq);
        }
        self.last_frame = Some(now);
        let d = seq.wrapping_sub(self.expected) & 0x7F;
        if ok && d == 0 {
            self.expected = (self.expected + 1) & 0x7F;
            self.asked = None;
            self.copies_since = None;
            self.last = Some(seq);
            return (true, None);
        }
        if ok && d >= 64 {
            self.last = Some(seq);
            self.copies_since.get_or_insert(now);
            return (false, None);
        }
        // ahead (frames lost), or damaged (its seq can't be trusted)
        let over = ok && self.last.is_none_or(|l| seq != (l + 1) & 0x7F);
        // (a damaged frame most likely took the next number: the link damages frames, it doesn't reorder them)
        self.last = if ok { Some(seq) } else { self.last.map(|l| (l + 1) & 0x7F) };
        let ask = match self.asked {
            Some((e, at)) if e == self.expected => over || (!ok && now.duration_since(at) >= ASK_GAP),
            _ => true,
        };
        (false, ask.then(|| self.ask(now)))
    }

    /// Time passing: a seq to ask for again, if it is time.
    pub fn tick(&mut self, now: Instant) -> Option<u8> {
        if !self.started {
            return None;
        }
        if let Some((e, at)) = self.asked
            && e == self.expected
        {
            let since = now.duration_since(at);
            let quiet = self.last_frame.is_none_or(|t| now.duration_since(t) >= ASK_QUIET);
            if (quiet && since >= ASK_QUIET) || since >= ASK_ANYWAY {
                return Some(self.ask(now));
            }
        }
        if self.copies_since.is_some_and(|t| now.duration_since(t) >= COPIES_ONLY)
            && self.asked.is_none_or(|(_, at)| now.duration_since(at) >= ASK_QUIET)
        {
            self.copies_since = Some(now);
            return Some(self.ask(now));
        }
        None
    }

    /// 08: carry on from `seq`.
    pub fn gone(&mut self, seq: u8) {
        *self = Sequencer::at(seq);
    }
}

/// What [`Picker`] asks the pedal for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// 0B: just that frame again.
    One(u8),
    /// 07: it and everything after it (asking for single frames didn't fill the gap in time).
    From(u8),
}

/// Ask a missing frame again at most this often (a frame asked for comes back behind what the pedal has queued: at
/// 0.4 s every frame was asked for twice, and sent twice).
const PICK_AGAIN: Duration = Duration::from_millis(1000);
/// A gap still open this long: ask 07 (everything from it), at most this often.
const PICK_GIVE_UP: Duration = Duration::from_secs(3);
/// 0Bs in one go, at most.
const PICK_MAX: usize = 16;

/// Numbered frames in order for a pedal that takes 0B (build 133, #84). [`Sequencer`] drops everything after a lost
/// or damaged frame and has it all sent again (07); at ~5 % of frames damaged over BlueZ most of the link went on
/// frames already had. This keeps the frames after a gap and asks only for the missing ones (0B each), then hands
/// the text on in order once the gap fills. A damaged frame's seq can't be trusted: it is taken as the one after the
/// last good one (the link damages frames, it doesn't reorder them), so a damaged last frame is asked for too.
#[derive(Debug)]
pub struct Picker {
    expected: u8,
    /// Frames after a gap, by seq.
    held: std::collections::HashMap<u8, Vec<u8>>,
    /// When each missing seq was last asked for.
    asked: std::collections::HashMap<u8, Instant>,
    /// The seq of the last frame (a damaged one: guessed).
    last: Option<u8>,
    /// A gap opened then (none: in order).
    gap_since: Option<Instant>,
    /// The last 07.
    from_at: Option<Instant>,
}

impl Picker {
    /// The next seq to take (every one before it was).
    pub fn expected(&self) -> u8 {
        self.expected
    }

    pub fn at(seq: u8) -> Picker {
        Picker {
            expected: seq & 0x7F,
            held: Default::default(),
            asked: Default::default(),
            last: None,
            gap_since: None,
            from_at: None,
        }
    }

    fn dist(&self, seq: u8) -> u8 {
        seq.wrapping_sub(self.expected) & 0x7F
    }

    fn missing(&mut self, upto: u8, now: Instant, asks: &mut Vec<Ask>) {
        for k in 0..self.dist(upto) {
            let s = (self.expected + k) & 0x7F;
            if asks.len() >= PICK_MAX {
                break;
            }
            if self.held.contains_key(&s) || self.asked.get(&s).is_some_and(|t| now.duration_since(*t) < PICK_AGAIN) {
                continue;
            }
            self.asked.insert(s, now);
            asks.push(Ask::One(s));
        }
    }

    /// A numbered frame: the text to hand on now (in order), and what to ask for.
    pub fn frame(&mut self, seq: u8, ok: bool, text: &[u8], now: Instant) -> (Vec<u8>, Vec<Ask>) {
        let mut asks = Vec::new();
        if !ok {
            let Some(l) = self.last else { return (vec![], asks) };
            let guess = (l + 1) & 0x7F;
            self.last = Some(guess);
            if self.dist(guess) < 64 && !self.held.contains_key(&guess) {
                self.gap_since.get_or_insert(now);
                self.missing((guess + 1) & 0x7F, now, &mut asks);
            }
            return (vec![], asks);
        }
        self.last = Some(seq);
        let d = self.dist(seq);
        if d >= 64 {
            return (vec![], asks); // a copy
        }
        if d > 0 {
            self.held.entry(seq).or_insert_with(|| text.to_vec());
            self.gap_since.get_or_insert(now);
            self.missing(seq, now, &mut asks);
            return (vec![], asks);
        }
        let mut out = text.to_vec();
        self.asked.remove(&self.expected);
        self.expected = (self.expected + 1) & 0x7F;
        while let Some(t) = self.held.remove(&self.expected) {
            out.extend(t);
            self.asked.remove(&self.expected);
            self.expected = (self.expected + 1) & 0x7F;
        }
        let e = self.expected;
        self.asked.retain(|s, _| s.wrapping_sub(e) & 0x7F < 64);
        self.gap_since = (!self.held.is_empty() || !self.asked.is_empty()).then_some(now);
        (out, asks)
    }

    /// Time passing: what to ask for again.
    pub fn tick(&mut self, now: Instant) -> Vec<Ask> {
        let mut asks = Vec::new();
        let Some(since) = self.gap_since else { return asks };
        if now.duration_since(since) >= PICK_GIVE_UP && self.from_at.is_none_or(|t| now.duration_since(t) >= PICK_GIVE_UP) {
            self.from_at = Some(now);
            self.asked.clear();
            asks.push(Ask::From(self.expected));
            return asks;
        }
        let top = self.held.keys().map(|s| self.dist(*s)).max().map_or(1, |d| d.max(1));
        let upto = (self.expected + top) & 0x7F;
        self.missing(upto, now, &mut asks);
        asks
    }

    /// 08: carry on from `seq`.
    pub fn gone(&mut self, seq: u8) {
        *self = Picker::at(seq);
    }

    /// Frames held after a gap.
    pub fn held(&self) -> usize {
        self.held.len()
    }
}

/// Flow control: bytes sent minus bytes the pedal has taken (its credits) stay within [`WINDOW`].
#[derive(Debug)]
pub struct Pacer {
    sent: u64,
    taken: u64,
    /// The last credit's count, as the pedal sent it.
    last: Option<u32>,
    window: u64,
}

impl Default for Pacer {
    fn default() -> Pacer {
        Pacer { sent: 0, taken: 0, last: None, window: WINDOW }
    }
}

impl Pacer {
    pub fn sent(&mut self, n: usize) {
        self.sent += n as u64;
    }

    /// A credit: the pedal's count of bytes taken, mod 2^21. Its count isn't reset when a host connects, so the first
    /// credit only says this connection's bytes reached a multiple of 256 of it: 256 of ours if it is 256 (the first
    /// connection since the pedal started), else at least 1 (an over-estimate of what is outstanding, by at most
    /// 255 bytes, which the window allows for). Later ones count from the one before.
    pub fn credit(&mut self, count: u32) {
        let count = count % WRAP;
        let gained = match self.last {
            Some(l) => u64::from((count + WRAP - l) % WRAP),
            None if count == 256 => 256,
            None => 1,
        };
        self.last = Some(count);
        self.taken = (self.taken + gained).min(self.sent);
    }

    pub fn outstanding(&self) -> u64 {
        self.sent - self.taken
    }

    /// Bytes that may be sent now.
    pub fn room(&self) -> u64 {
        self.window.saturating_sub(self.outstanding())
    }

    /// Take everything sent as taken (a lost credit, see [`STALL`]).
    fn forgive(&mut self) {
        self.taken = self.sent;
    }
}

/// A MIDI link to the pedal: whole MIDI messages out, MIDI bytes in.
pub trait Midi: Send {
    fn send(&mut self, msg: Vec<u8>) -> Io<()>;
    /// Waits up to `wait`: Ok(Some(bytes)) (whole messages), Ok(None) when nothing came, Err when the link is gone.
    fn recv(&mut self, wait: Duration) -> Io<Option<Vec<u8>>>;
}

/// Where numbered text stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Sync {
    /// Syncs sent, the last at `at`: numbered frames are older than the answer, so dropped.
    Waiting { tries: u32, at: Instant },
    /// The answer came: numbered frames from its seq.
    Numbered,
    /// No answer (v48, v49: unnumbered text; v50: numbered from the first good frame), or not started.
    Unsynced,
}

/// The serial channel over a [`Midi`] link: what the worker reads and writes.
pub struct TunnelPort<M: Midi> {
    midi: M,
    /// A SysEx being gathered (the link delivers whole messages, but nothing depends on it).
    sysex: Option<Vec<u8>>,
    /// Whole lines, to read.
    text: VecDeque<u8>,
    /// The line being received (held back, so a line cut by lost text (08) can be dropped whole).
    line: Vec<u8>,
    /// Text was lost: drop up to the next line end (the rest of a cut line).
    skip_line: bool,
    seq: Sequencer,
    /// Build 133: the pedal takes 0B: this instead of `seq`.
    picker: Option<Picker>,
    /// Build 135: the pedal takes 0C: what goes to it is numbered, checked and answered.
    checks: bool,
    /// Build 136: its control messages carry a check byte ([`whole`]).
    controls: bool,
    /// Build 137: frames taken are confirmed (0E); `confirmed`: the next seq last confirmed; `confirm_due`: since when
    /// a frame taken waits to be.
    confirms: bool,
    confirmed: u8,
    confirm_due: Option<Instant>,
    /// When the last confirmation went, and how many times it has gone again since.
    confirm_sent: Option<Instant>,
    confirm_repeats: u8,
    out_seq: u8,
    /// 0C frames sent and not answered yet (seq, frame), oldest first; `out_at`: when the oldest last went.
    unanswered: VecDeque<(u8, Vec<u8>)>,
    out_at: Option<Instant>,
    /// What the link did since the last summary in the activity log.
    stats: LinkStats,
    sync: Sync,
    sync_wait: Duration,
    /// When anything last came from the pedal; `quiet_lost`: how long nothing may come ([`QUIET_LOST`]).
    heard: Instant,
    quiet_lost: Duration,
    pacer: Pacer,
    /// Waiting for room since then, with no credit coming.
    stalled: Option<Instant>,
    /// The link dropped (after the text that came before it is read).
    lost: Option<String>,
}

impl<M: Midi> TunnelPort<M> {
    pub fn new(midi: M) -> TunnelPort<M> {
        TunnelPort {
            midi,
            sysex: None,
            text: VecDeque::new(),
            line: Vec::new(),
            skip_line: false,
            seq: Sequencer::default(),
            picker: None,
            checks: false,
            controls: false,
            confirms: false,
            confirmed: 0,
            confirm_due: None,
            confirm_sent: None,
            confirm_repeats: 0,
            out_seq: 0,
            unanswered: VecDeque::new(),
            out_at: None,
            stats: LinkStats::new(),
            sync: Sync::Unsynced,
            sync_wait: SYNC_WAIT,
            heard: Instant::now(),
            quiet_lost: QUIET_LOST,
            pacer: Pacer::default(),
            stalled: None,
            lost: None,
        }
    }

    /// Open the tunnel: the pedal then answers here and sends its status line. Syncs the numbering (blocks until the
    /// pedal answers, or up to [`SYNC_TRIES`] × [`SYNC_WAIT`] for one that doesn't): nothing is sent through before,
    /// so no reply can come before the answer and be dropped.
    pub fn start(&mut self) -> Io<()> {
        self.midi.send(control(SYNC, 1))?; // (01: frames confirmed, build 137; ignored before)
        // (opens it on v48 / v49, which don't know 09)
        self.midi.send(frame(&[]))?;
        self.sync = Sync::Waiting { tries: 1, at: Instant::now() };
        while matches!(self.sync, Sync::Waiting { .. }) {
            self.pump(READ_WAIT)?;
        }
        Ok(())
    }

    #[cfg(test)]
    pub fn sync_wait(mut self, d: Duration) -> Self {
        self.sync_wait = d;
        self
    }

    #[cfg(test)]
    pub fn quiet_lost(mut self, d: Duration) -> Self {
        self.quiet_lost = d;
        self
    }

    #[cfg(test)]
    pub fn sync_state(&self) -> Sync {
        self.sync
    }

    /// MIDI bytes from the pedal: tunnel text and credits; anything else (its MIDI out, clock) is skipped.
    fn input(&mut self, bytes: &[u8]) {
        for &b in bytes {
            match b {
                0xF0 => self.sysex = Some(vec![0xF0]),
                0xF7 => {
                    if let Some(mut m) = self.sysex.take() {
                        m.push(0xF7);
                        if !whole(&m, self.controls) {
                            self.stats.bad_ctl += 1;
                            note(format!("a damaged message from the pedal, dropped: {}", open_stomp::midi::hex(&m)));
                            continue;
                        }
                        match parse(&m) {
                            Some(Inbound::Text(t)) => self.deliver(t),
                            Some(Inbound::Numbered { .. }) if matches!(self.sync, Sync::Waiting { .. }) => {} // older than the sync
                            Some(Inbound::Synced { seq, picks, checks, controls, windows }) => {
                                // (a later answer, to a sync sent again, changes nothing once in step)
                                if self.sync != Sync::Numbered {
                                    note(format!(
                                        "in step: numbered text from {seq}{}{}",
                                        if picks { "; a missing frame is asked for alone" } else { "" },
                                        if checks { "; commands checked and answered" } else { "" }
                                    ));
                                    if windows && picks {
                                        note("frames confirmed as they come (the pedal holds back the rest)");
                                    }
                                    self.sync = Sync::Numbered;
                                    self.seq = Sequencer::at(seq);
                                    self.picker = picks.then(|| Picker::at(seq));
                                    self.checks = checks;
                                    self.controls = controls;
                                    // (the confirmations count frames in order: the picker's; a pedal with 08 has it)
                                    self.confirms = windows && picks;
                                    self.confirmed = seq & 0x7F;
                                    self.confirm_due = None;
                                    self.confirm_sent = None;
                                    self.out_seq = 0;
                                    self.unanswered.clear();
                                }
                            }
                            Some(Inbound::Taken(s)) => {
                                if let Some(i) = self.unanswered.iter().position(|(q, _)| *q == s) {
                                    self.unanswered.drain(..=i);
                                    self.out_at = (!self.unanswered.is_empty()).then(Instant::now);
                                }
                            }
                            Some(Inbound::Numbered { seq, text, ok }) if self.picker.is_some() => {
                                self.stats.frames += 1;
                                self.stats.bytes += m.len();
                                if !ok {
                                    self.stats.damaged += 1;
                                }
                                let p = self.picker.as_mut().expect("picker");
                                let (out, asks) = p.frame(seq, ok, text, Instant::now());
                                let text = out;
                                self.deliver(&text);
                                self.ask(&asks);
                                self.confirm();
                            }
                            Some(Inbound::Numbered { seq, text, ok }) => {
                                self.stats.frames += 1;
                                self.stats.bytes += m.len();
                                if !ok {
                                    self.stats.damaged += 1;
                                }
                                let (take, ask) = self.seq.frame(seq, ok, Instant::now());
                                if take {
                                    self.deliver(text);
                                }
                                if let Some(s) = ask {
                                    self.ask(&[Ask::From(s)]);
                                }
                            }
                            Some(Inbound::Gone(seq)) => {
                                note(format!("the pedal no longer had the text asked for again: lost (on from {seq})"));
                                self.seq.gone(seq);
                                if let Some(p) = &mut self.picker {
                                    p.gone(seq);
                                }
                                self.line.clear();
                                self.skip_line = true;
                            }
                            Some(Inbound::Credit(c)) => {
                                let before = self.pacer.outstanding();
                                self.pacer.credit(c);
                                if self.pacer.outstanding() < before {
                                    self.stalled = None;
                                }
                            }
                            None => {}
                        }
                    }
                }
                0xF8.. => {} // real-time, also inside SysEx
                0x80.. => self.sysex = None,
                _ => {
                    if let Some(m) = &mut self.sysex {
                        m.push(b);
                    }
                }
            }
        }
    }

    /// Text in order: whole lines go to the reader.
    fn deliver(&mut self, text: &[u8]) {
        for &b in text {
            if self.skip_line {
                self.skip_line = b != b'\n';
                continue;
            }
            self.line.push(b);
            if b == b'\n' {
                self.text.extend(self.line.drain(..));
            }
        }
    }

    /// Take what the link has, waiting up to `wait` for the first of it. Err: the link is gone.
    fn pump(&mut self, wait: Duration) -> Io<()> {
        if let Some(why) = &self.lost {
            return Err(Error::new(ErrorKind::BrokenPipe, why.clone()));
        }
        let mut wait = wait;
        loop {
            match self.midi.recv(wait) {
                Ok(Some(b)) => {
                    self.heard = Instant::now();
                    self.input(&b);
                }
                Ok(None) => break,
                Err(e) => {
                    self.lost = Some(e.to_string());
                    return Err(e);
                }
            }
            wait = Duration::ZERO;
        }
        if self.heard.elapsed() >= self.quiet_lost {
            let why = format!("nothing from the pedal for {} s", self.quiet_lost.as_secs());
            note(format!("{why}: connecting again"));
            self.lost = Some(why.clone());
            return Err(Error::new(ErrorKind::BrokenPipe, why));
        }
        if let Sync::Waiting { tries, at } = self.sync
            && at.elapsed() >= self.sync_wait
        {
            if tries < SYNC_TRIES {
                note("no answer to the sync yet: again");
                self.midi.send(control(SYNC, 1))?;
                self.sync = Sync::Waiting { tries: tries + 1, at: Instant::now() };
            } else {
                note("the pedal doesn't sync (firmware before v50b): text taken as it comes");
                self.sync = Sync::Unsynced;
            }
        }
        if self.out_at.is_some_and(|t| t.elapsed() >= RESEND_OUT) && !self.unanswered.is_empty() {
            note(format!(
                "the pedal didn't answer command frame {}: sent again{}",
                self.unanswered[0].0,
                if self.unanswered.len() > 1 { format!(" with the {} after it", self.unanswered.len() - 1) } else { String::new() }
            ));
            self.stats.resent_out += self.unanswered.len() as u32;
            for (_, f) in &self.unanswered {
                self.midi.send(f.clone())?;
            }
            self.out_at = Some(Instant::now());
        }
        if self.confirm_due.is_some_and(|t| t.elapsed() >= CONFIRM_LATE) {
            self.confirm();
        } else if self.confirms
            && self.confirm_due.is_none()
            && self.confirm_repeats < CONFIRM_REPEATS
            && self.confirm_sent.is_some_and(|t| t.elapsed() >= CONFIRM_AGAIN)
        {
            // (nothing new since the last: it may not have arrived)
            self.midi.send(control(CONFIRM, self.confirmed))?;
            self.confirm_sent = Some(Instant::now());
            self.confirm_repeats += 1;
        }
        if let Some(p) = &mut self.picker {
            let asks = p.tick(Instant::now());
            self.ask(&asks);
        } else if let Some(s) = self.seq.tick(Instant::now()) {
            self.ask(&[Ask::From(s)]);
        }
        if self.stats.since.elapsed() >= STATS_EVERY {
            let held = self.picker.as_ref().map_or(0, Picker::held);
            if let Some(s) = self.stats.summary(held) {
                note(s);
            }
            self.stats = LinkStats::new();
        }
        Ok(())
    }

    /// Build 137: tell the pedal which frames are taken (0E <the next expected>) once [`CONFIRM_EVERY`] wait, or the
    /// first of them has waited [`CONFIRM_LATE`]; it holds back what's past 6 unconfirmed.
    fn confirm(&mut self) {
        let Some(p) = &self.picker else { return };
        if !self.confirms {
            return;
        }
        let e = p.expected();
        let n = e.wrapping_sub(self.confirmed) & 0x7F;
        if n == 0 {
            self.confirm_due = None;
        } else if n >= CONFIRM_EVERY || self.confirm_due.is_some_and(|t| t.elapsed() >= CONFIRM_LATE) {
            if self.midi.send(control(CONFIRM, e)).is_ok() {
                self.confirmed = e;
                self.confirm_due = None;
                self.confirm_sent = Some(Instant::now());
                self.confirm_repeats = 0;
            }
        } else if self.confirm_due.is_none() {
            self.confirm_due = Some(Instant::now());
        }
    }

    /// Ask for frames again (07 or 0B), noted in the activity log.
    fn ask(&mut self, asks: &[Ask]) {
        if asks.is_empty() {
            return;
        }
        let mut one = Vec::new();
        for a in asks {
            match *a {
                Ask::One(s) => {
                    self.stats.asked_one += 1;
                    one.push(s.to_string());
                    let _ = self.midi.send(control(JUST, s));
                }
                Ask::From(s) => {
                    self.stats.asked_from += 1;
                    note(format!("asked for everything again from frame {s}"));
                    let _ = self.midi.send(control(AGAIN, s));
                }
            }
        }
        if !one.is_empty() {
            note(format!("missing or damaged: asked again for frame {}", one.join(", ")));
        }
    }

    #[cfg(test)]
    pub fn pacer(&self) -> &Pacer {
        &self.pacer
    }
}

impl<M: Midi> Read for TunnelPort<M> {
    fn read(&mut self, buf: &mut [u8]) -> Io<usize> {
        if self.text.is_empty() && self.pump(READ_WAIT).is_err() {
            return Ok(0); // gone: the worker takes 0 as unplugged
        }
        if self.text.is_empty() {
            return Err(ErrorKind::TimedOut.into());
        }
        let n = buf.len().min(self.text.len());
        for (d, s) in buf.iter_mut().zip(self.text.drain(..n)) {
            *d = s;
        }
        Ok(n)
    }
}

impl<M: Midi> Write for TunnelPort<M> {
    /// One frame's worth at most, once the window has room for it; `TimedOut` if it doesn't within [`WRITE_WAIT`].
    fn write(&mut self, buf: &[u8]) -> Io<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let n = buf.len().min(FRAME_RAW);
        self.pump(Duration::ZERO)?;
        let end = Instant::now() + WRITE_WAIT;
        while self.pacer.room() < n as u64 {
            let since = *self.stalled.get_or_insert_with(Instant::now);
            if since.elapsed() >= STALL {
                self.pacer.forgive();
                self.stalled = None;
                break;
            }
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(ErrorKind::TimedOut.into());
            }
            self.pump(left.min(Duration::from_millis(10)))?;
        }
        self.stalled = None;
        if self.checks {
            // (at most UNANSWERED_MAX waiting for their 0D: the pedal drops a frame ahead of a gap)
            while self.unanswered.len() >= UNANSWERED_MAX {
                if Instant::now() >= end {
                    return Err(ErrorKind::TimedOut.into());
                }
                self.pump(Duration::from_millis(10))?;
            }
            let f = checked_frame(self.out_seq, &buf[..n]);
            self.midi.send(f.clone())?;
            if self.unanswered.is_empty() {
                self.out_at = Some(Instant::now());
            }
            self.unanswered.push_back((self.out_seq, f));
            self.out_seq = (self.out_seq + 1) & 0x7F;
        } else {
            self.midi.send(frame(&buf[..n]))?;
        }
        self.pacer.sent(n);
        Ok(n)
    }

    fn flush(&mut self) -> Io<()> {
        Ok(())
    }
}

/// Bytes from the BLE link thread to the connected port.
enum Inbox {
    Bytes(Vec<u8>),
    Lost(String),
}

#[derive(Default)]
struct Seen {
    /// "Open Stomp (Bluetooth)" while one is in range.
    ports: Vec<String>,
    /// Where the connected port's input goes.
    sink: Option<Sender<Inbox>>,
    /// The pedal connects but can't be written to (BlueZ, see the library's `ble` docs): don't try again for a while.
    blocked: Option<Instant>,
    unavailable: bool,
}

/// Finds pedals running the custom firmware over Bluetooth and connects to one: the library's BLE-MIDI link, for
/// "Open Stomp" only (the hub's engine has its own, for stock names; each has its own adapter session).
pub struct Central {
    ble: Arc<Ble>,
    seen: Arc<Mutex<Seen>>,
    /// After a failed connect, the next try.
    retry_at: Option<Instant>,
}

/// How long after a failed connect to try again (a try itself can take ~15 s).
const RETRY: Duration = Duration::from_secs(5);
const BLOCKED_RETRY: Duration = Duration::from_secs(15);

/// A note on stderr, for hardware tests.
fn note(text: impl std::fmt::Display) {
    eprintln!("custom firmware over Bluetooth: {text}");
    crate::fw_log::push(crate::fw_log::Entry::new(crate::fw_log::Topic::Bluetooth, text.to_string(), ""));
}

impl Central {
    pub fn spawn() -> Central {
        let seen = Arc::new(Mutex::new(Seen::default()));
        let s = seen.clone();
        let ble = Ble::spawn_for("Open Stomp Manager (custom firmware)".into(), is_open_stomp, move |e| {
            let mut s = s.lock().unwrap();
            let lost = |s: &mut Seen, why: String| {
                if let Some(t) = s.sink.take() {
                    let _ = t.send(Inbox::Lost(why));
                }
            };
            match e {
                Event::Ports(p) => {
                    if p != s.ports {
                        note(if p.is_empty() { "nothing in range".to_string() } else { format!("in range: {}", p.join(", ")) });
                    }
                    s.ports = p;
                }
                Event::Input(b) => {
                    if let Some(t) = &s.sink {
                        let _ = t.send(Inbox::Bytes(b));
                    }
                }
                Event::Lost(why) => {
                    let why = why.unwrap_or_else(|| "the Bluetooth connection dropped".into());
                    note(format!("connection lost: {why}"));
                    lost(&mut s, why)
                }
                Event::Blocked(why) => {
                    note(format!("{why} (next try in {} s)", BLOCKED_RETRY.as_secs()));
                    s.blocked = Some(Instant::now());
                    lost(&mut s, why);
                }
                Event::Note(text) => note(text),
                Event::Unavailable(why) => {
                    note(format!("Bluetooth is unavailable: {why}"));
                    s.unavailable = true;
                }
            }
        });
        Central { ble: Arc::new(ble), seen, retry_at: None }
    }

    /// A pedal in range ("Open Stomp (Bluetooth)"), unless a try failed a moment ago.
    pub fn find(&self) -> Option<String> {
        if self.retry_at.is_some_and(|t| Instant::now() < t) {
            return None;
        }
        let s = self.seen.lock().unwrap();
        if s.unavailable || s.blocked.is_some_and(|t| t.elapsed() < BLOCKED_RETRY) {
            return None;
        }
        s.ports.iter().find(|p| p.strip_suffix(BLE_PORT_SUFFIX).is_some_and(is_open_stomp)).cloned()
    }

    /// Connect (blocks up to ~20 s) and start the tunnel.
    pub fn open(&mut self, port: &str) -> Io<Box<dyn Port>> {
        note(format!("connecting to {port}"));
        let t = Instant::now();
        let r = self.try_open(port);
        match &r {
            Ok(_) => note(format!("connected to {port} in {:.1} s", t.elapsed().as_secs_f32())),
            Err(e) => note(format!("couldn't connect to {port} after {:.1} s: {e} (next try in {} s)", t.elapsed().as_secs_f32(), RETRY.as_secs())),
        }
        self.retry_at = r.is_err().then(|| Instant::now() + RETRY);
        r
    }

    fn try_open(&mut self, port: &str) -> Io<Box<dyn Port>> {
        let (tx, rx) = mpsc::channel();
        self.seen.lock().unwrap().sink = Some(tx);
        if let Err(e) = self.ble.connect(port) {
            self.seen.lock().unwrap().sink = None;
            return Err(Error::other(e));
        }
        let mut p = TunnelPort::new(BleMidi { ble: self.ble.clone(), rx });
        p.start()?;
        Ok(Box::new(p))
    }
}

/// The connected pedal over the library's link. Dropping it disconnects.
struct BleMidi {
    ble: Arc<Ble>,
    rx: Receiver<Inbox>,
}

impl Midi for BleMidi {
    fn send(&mut self, msg: Vec<u8>) -> Io<()> {
        if self.ble.send(vec![msg]) { Ok(()) } else { Err(Error::new(ErrorKind::BrokenPipe, "Bluetooth stopped")) }
    }

    fn recv(&mut self, wait: Duration) -> Io<Option<Vec<u8>>> {
        let r = if wait.is_zero() {
            self.rx.try_recv().map_err(|e| match e {
                mpsc::TryRecvError::Empty => RecvTimeoutError::Timeout,
                mpsc::TryRecvError::Disconnected => RecvTimeoutError::Disconnected,
            })
        } else {
            self.rx.recv_timeout(wait)
        };
        match r {
            Ok(Inbox::Bytes(b)) => Ok(Some(b)),
            Ok(Inbox::Lost(why)) => Err(Error::new(ErrorKind::BrokenPipe, why)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => Err(Error::new(ErrorKind::BrokenPipe, "the Bluetooth connection dropped")),
        }
    }
}

impl Drop for BleMidi {
    fn drop(&mut self) {
        note("disconnecting");
        self.ble.disconnect();
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A pedal at the other end of the tunnel, as ble.c has it: frames in (checked), bytes taken a few at a time
    /// (`take`), credits every 256 bytes from a count that may not start at 0, and text it was given to send.
    pub struct FakeModule {
        /// Bytes received and not yet taken by the pedal.
        pub inflight: VecDeque<u8>,
        pub max_inflight: usize,
        /// The pedal's count (ble.c `sin_used`) and its last credit (`sin_credit`).
        pub used: u32,
        pub credited: u32,
        /// Bytes taken per `recv` call.
        pub rate: usize,
        /// MIDI bytes to deliver to the host.
        pub out: VecDeque<u8>,
        pub frames: usize,
        pub gone: bool,
        /// v50: text goes out numbered (06), kept for a resend (`hist`: every frame made, `snd`: the next to go out,
        /// `keep`: how many the pedal keeps); `asked`: the 07s received.
        pub numbered: bool,
        pub hist: Vec<Vec<u8>>,
        pub snd: usize,
        pub keep: usize,
        pub asked: Vec<u8>,
        /// Frames (by number made) the link loses, or damages, the next time they go out; and the first frame whose
        /// text contains one of these.
        pub drop: Vec<usize>,
        pub corrupt: Vec<usize>,
        pub drop_with: Vec<&'static [u8]>,
        pub corrupt_with: Vec<&'static [u8]>,
        /// v50b: answers a sync (09) with 0A; `base`: the numbering's start (it isn't always 0); `syncs`: the 09s
        /// received; `lose_answers`: answers the link loses.
        pub answers_sync: bool,
        pub base: usize,
        pub syncs: usize,
        pub lose_answers: usize,
        /// Build 133: takes 0B (says so in the sync's answer); `picked`: the 0Bs received.
        pub picks: bool,
        pub picked: Vec<u8>,
        /// Build 135: takes 0C (says so in the sync's answer); `in_seq`: the next it takes; `checked_in`: 0C frames
        /// received; `lose_in` / `damage_in`: which of them (by that count) the link loses / damages.
        pub checks: bool,
        pub in_seq: u8,
        pub checked_in: usize,
        pub lose_in: Vec<usize>,
        pub damage_in: Vec<usize>,
        /// Build 137: holds back frames past 6 unconfirmed when the host's sync asks (`09 01`); `acked`: frames
        /// before it confirmed; `confirms`: the 0Es received; `most_out`: the most unconfirmed seen.
        pub windows: bool,
        pub win_on: bool,
        pub acked: usize,
        pub confirms: usize,
        pub most_out: usize,
        /// 0Es (by count received) the link loses.
        pub lose_confirms: Vec<usize>,
    }

    impl FakeModule {
        pub fn new(used: u32, rate: usize) -> FakeModule {
            FakeModule {
                inflight: VecDeque::new(),
                max_inflight: 0,
                used,
                credited: used - used % 256,
                rate,
                out: VecDeque::new(),
                frames: 0,
                gone: false,
                numbered: false,
                hist: Vec::new(),
                snd: 0,
                keep: 64,
                asked: Vec::new(),
                drop: Vec::new(),
                corrupt: Vec::new(),
                drop_with: Vec::new(),
                corrupt_with: Vec::new(),
                answers_sync: false,
                base: 0,
                syncs: 0,
                lose_answers: 0,
                picks: false,
                picked: Vec::new(),
                checks: false,
                in_seq: 0,
                checked_in: 0,
                lose_in: Vec::new(),
                damage_in: Vec::new(),
                windows: false,
                win_on: false,
                acked: 0,
                confirms: 0,
                most_out: 0,
                lose_confirms: Vec::new(),
            }
        }

        /// A v50b pedal (numbered text, sync).
        pub fn v50(mut self) -> FakeModule {
            self.numbered = true;
            self.answers_sync = true;
            self
        }

        fn seq(&self, k: usize) -> u8 {
            ((k + self.base) & 127) as u8
        }

        /// ble.c `hist_feed`: the frames not yet sent go out (some lost or damaged by the link).
        fn feed(&mut self) {
            while self.snd < self.hist.len() && !(self.win_on && self.snd - self.acked.min(self.snd) >= 6) {
                let (k, mut f) = (self.snd, self.hist[self.snd].clone());
                self.snd += 1;
                let text = &f[6..f.len() - 3];
                let has = |pats: &mut Vec<&'static [u8]>| {
                    let i = pats.iter().position(|p| text.windows(p.len()).any(|w| w == *p));
                    i.map(|i| pats.remove(i)).is_some()
                };
                if let Some(i) = self.drop.iter().position(|&d| d == k) {
                    self.drop.remove(i);
                    continue;
                }
                if has(&mut self.drop_with) {
                    continue;
                }
                let damage = self.corrupt.iter().position(|&d| d == k).map(|i| self.corrupt.remove(i)).is_some();
                if damage || has(&mut self.corrupt_with) {
                    f[6] ^= 0x01;
                }
                self.out.extend(f);
                if self.win_on {
                    self.most_out = self.most_out.max(self.snd - self.acked.min(self.snd));
                }
            }
        }

        /// ble.c `hist_feed` on a 07: again from `seq` if it is kept, else 08 with the next to go.
        fn resend(&mut self, seq: u8) {
            let top = self.hist.len();
            let d = ((top + self.base) as u32).wrapping_sub(u32::from(seq)) as usize & 127;
            if d >= 1 && d <= self.keep && d <= top {
                self.snd = self.snd.min(top - d);
            } else if d != 0 {
                let next = self.seq(self.snd);
                if self.checks {
                    self.out.extend(ctl(0x08, &[next]));
                } else {
                    self.out.extend([0xF0, 0x7D, b'O', b'S', 0x08, next, 0xF7]);
                }
            }
            self.feed();
        }

        /// A frame from the host, checked as ble.c reads it.
        pub fn frame_in(&mut self, m: &[u8]) {
            if m[..5] == [0xF0, 0x7D, b'O', b'S', 0x09] {
                assert!(m.len() == 6 || m.len() == 7);
                self.syncs += 1;
                self.win_on = self.windows && m.len() == 7 && m[5] & 1 != 0;
                self.acked = self.snd;
                if self.answers_sync {
                    self.feed();
                    if self.lose_answers > 0 {
                        self.lose_answers -= 1;
                    } else {
                        let next = self.seq(self.snd);
                        if self.picks || self.checks {
                            let flags = u8::from(self.picks) | (u8::from(self.checks) * 6) | (u8::from(self.windows) * 8);
                            self.out.extend(ctl(0x0A, &[next, flags]));
                        } else {
                            self.out.extend([0xF0, 0x7D, b'O', b'S', 0x0A, next, 0xF7]);
                        }
                        self.in_seq = 0;
                    }
                }
                return;
            }
            if m[..5] == [0xF0, 0x7D, b'O', b'S', 0x0E] {
                assert!(self.win_on, "0E to a pedal that didn't say it holds back");
                assert_eq!((m.len(), m[6]), (7, 0xF7));
                self.confirms += 1;
                if self.lose_confirms.contains(&self.confirms) {
                    return;
                }
                let d = u32::from(self.seq(self.snd)).wrapping_sub(u32::from(m[5])) as usize & 127;
                if d <= self.snd - self.acked.min(self.snd) {
                    self.acked = self.snd - d;
                }
                self.feed();
                return;
            }
            if m[..5] == [0xF0, 0x7D, b'O', b'S', 0x0B] {
                assert!(self.picks, "0B to a pedal that didn't say it takes it");
                assert_eq!((m.len(), m[6]), (7, 0xF7));
                self.picked.push(m[5]);
                // ble.c hist_feed: that one again if it went out and is kept (one not made yet: nothing)
                let top = self.hist.len();
                let d = ((top + self.base) as u32).wrapping_sub(u32::from(m[5])) as usize & 127;
                if d >= 1 && d <= self.keep && d <= top && top - d < self.snd {
                    let f = self.hist[top - d].clone();
                    self.out.extend(f);
                }
                return;
            }
            if m[..5] == [0xF0, 0x7D, b'O', b'S', 0x07] {
                assert_eq!((m.len(), m[6]), (7, 0xF7));
                self.asked.push(m[5]);
                return self.resend(m[5]);
            }
            if m[..5] == [0xF0, 0x7D, b'O', b'S', 0x0C] {
                // ble.c frame_in, build 135: checked, taken once and in order, answered 0D
                assert!(self.checks, "0C to a pedal that didn't say it takes it");
                let k = self.checked_in;
                self.checked_in += 1;
                if let Some(i) = self.lose_in.iter().position(|&d| d == k) {
                    self.lose_in.remove(i);
                    return;
                }
                let mut m = m.to_vec();
                if let Some(i) = self.damage_in.iter().position(|&d| d == k) {
                    self.damage_in.remove(i);
                    m[6] ^= 0x01;
                }
                let n = m.len();
                let body = &m[5..n - 3];
                if fletcher(body.iter().copied()) != (m[n - 3], m[n - 2]) {
                    return;
                }
                let s = m[5];
                let d = s.wrapping_sub(self.in_seq) & 0x7F;
                if d != 0 && d < 64 {
                    return;
                }
                self.out.extend(ctl(0x0D, &[s]));
                if d != 0 {
                    return;
                }
                self.in_seq = (self.in_seq + 1) & 0x7F;
                self.frames += 1;
                self.inflight.extend(unpack(&m[6..n - 3]));
                self.max_inflight = self.max_inflight.max(self.inflight.len());
                return;
            }
            assert_eq!(m[..5], [0xF0, 0x7D, b'O', b'S', 0x04]);
            assert_eq!(*m.last().unwrap(), 0xF7);
            assert!(m.len() - 2 <= 320, "a frame of {} bytes after F0 overflows the pedal's buffer", m.len() - 2);
            assert!(m[1..m.len() - 1].iter().all(|b| *b < 0x80));
            self.frames += 1;
            self.inflight.extend(unpack(&m[5..m.len() - 1]));
            self.max_inflight = self.max_inflight.max(self.inflight.len());
        }

        /// The pedal's main loop taking up to `rate` bytes; returns them.
        pub fn take(&mut self) -> Vec<u8> {
            let n = self.rate.min(self.inflight.len());
            let got: Vec<u8> = self.inflight.drain(..n).collect();
            for _ in 0..n {
                self.used = (self.used + 1) % WRAP;
                if (self.used + WRAP - self.credited) % WRAP >= 256 {
                    self.credited = self.used;
                    let u = self.used;
                    let p = [(u & 127) as u8, (u >> 7 & 127) as u8, (u >> 14 & 127) as u8];
                    if self.checks {
                        self.out.extend(ctl(0x05, &p));
                    } else {
                        self.out.extend([0xF0, 0x7D, b'O', b'S', 0x05, p[0], p[1], p[2], 0xF7]);
                    }
                }
            }
            got
        }

        /// Text as ble_text sends it: 02 frames of up to 200 characters.
        pub fn say(&mut self, text: &[u8]) {
            for piece in text.chunks(200) {
                if self.numbered {
                    let seq = self.seq(self.hist.len());
                    let (a, b) = fletcher(std::iter::once(seq).chain(piece.iter().copied()));
                    let mut f = vec![0xF0, 0x7D, b'O', b'S', 0x06, seq];
                    f.extend(piece);
                    f.extend([a, b, 0xF7]);
                    self.hist.push(f);
                    continue;
                }
                self.out.extend([0xF0, 0x7D, b'O', b'S', 0x02]);
                self.out.extend(piece);
                self.out.push_back(0xF7);
            }
            self.feed();
        }

        /// What the link would deliver now (cut anywhere, to show nothing depends on whole messages).
        pub fn deliver(&mut self, max: usize) -> Option<Vec<u8>> {
            let n = max.min(self.out.len());
            (n > 0).then(|| self.out.drain(..n).collect())
        }
    }

    /// A control message as the pedal sends it from build 136 (with its check byte).
    pub fn ctl(kind: u8, p: &[u8]) -> Vec<u8> {
        let mut m = vec![0xF0, 0x7D, b'O', b'S', kind];
        m.extend(p);
        m.extend([ctl_check(kind, p), 0xF7]);
        m
    }

    /// The fake as a [`Midi`] link; `sink` gets the bytes the pedal takes.
    struct Fake {
        m: Arc<Mutex<FakeModule>>,
        sink: Arc<Mutex<Vec<u8>>>,
    }

    impl Midi for Fake {
        fn send(&mut self, msg: Vec<u8>) -> Io<()> {
            self.m.lock().unwrap().frame_in(&msg);
            Ok(())
        }
        fn recv(&mut self, _wait: Duration) -> Io<Option<Vec<u8>>> {
            let mut m = self.m.lock().unwrap();
            if m.gone && m.out.is_empty() {
                return Err(Error::new(ErrorKind::BrokenPipe, "gone"));
            }
            let got = m.take();
            self.sink.lock().unwrap().extend(got);
            Ok(m.deliver(37))
        }
    }

    type Rig = (TunnelPort<Fake>, Arc<Mutex<FakeModule>>, Arc<Mutex<Vec<u8>>>);

    fn port(used: u32, rate: usize) -> Rig {
        let m = Arc::new(Mutex::new(FakeModule::new(used, rate)));
        let sink = Arc::new(Mutex::new(Vec::new()));
        (TunnelPort::new(Fake { m: m.clone(), sink: sink.clone() }).sync_wait(Duration::from_millis(10)), m, sink)
    }

    /// As fw.rs `Link::write`: everything, trying again while the window is full.
    fn write_all(p: &mut impl Write, data: &[u8]) {
        let mut at = 0;
        while at < data.len() {
            match p.write(&data[at..]) {
                Ok(n) => at += n,
                Err(e) if e.kind() == ErrorKind::TimedOut => {}
                Err(e) => panic!("{e}"),
            }
        }
    }

    #[test]
    fn names() {
        assert!(is_open_stomp(NAME));
        assert!(is_open_stomp("Open Stomp:Open Stomp Bluetooth"));
        // the stock engine leaves it alone, and this link leaves stock pedals alone
        assert!(!is_stomp_port(NAME) && !is_stomp_port("Open Stomp (Bluetooth)"));
        assert!(!open_stomp::is_bluez_port("Open Stomp:Open Stomp Bluetooth 128:0"));
        assert!(!is_open_stomp("JME STOMPBOX") && !is_open_stomp("Soran Dual Stomp"));
    }

    #[test]
    fn pack_and_unpack() {
        assert_eq!(pack(&[0x80, 0x01, 0xFF]), [0b101, 0x00, 0x01, 0x7F]);
        assert_eq!(pack(&[1, 2, 3, 4, 5, 6, 0x87, 0x88]), [0x40, 1, 2, 3, 4, 5, 6, 7, 0x01, 8]);
        assert!(pack(&[]).is_empty());
        let all: Vec<u8> = (0..=255).collect();
        for n in 0..=all.len() {
            let p = pack(&all[..n]);
            assert!(p.iter().all(|b| *b < 0x80));
            assert_eq!(p.len(), n + n.div_ceil(7));
            assert_eq!(unpack(&p), &all[..n], "{n}");
        }
    }

    #[test]
    fn frames_fit_the_pedal() {
        let data: Vec<u8> = (0..1000u32).map(|i| (i * 37 % 256) as u8).collect();
        let f = frames(&data);
        assert_eq!(f.len(), 4); // 252 252 252 244
        let mut back = Vec::new();
        for m in &f {
            assert_eq!(m[..5], [0xF0, 0x7D, 0x4F, 0x53, 0x04]);
            assert_eq!(*m.last().unwrap(), 0xF7);
            assert!(m.len() - 7 <= 288, "packed payload {}", m.len() - 7);
            assert!(m.len() - 2 <= 320);
            back.extend(unpack(&m[5..m.len() - 1]));
        }
        assert_eq!(back, data);
        assert_eq!(frame(&[]), [0xF0, 0x7D, 0x4F, 0x53, 0x04, 0xF7]);
        // through the port: a long write goes out a frame at a time
        let (mut p, m, _) = port(0, 10_000);
        assert_eq!(p.write(&data).unwrap(), FRAME_RAW);
        assert_eq!(m.lock().unwrap().frames, 1);
    }

    #[test]
    fn text_across_frames() {
        let (mut p, m, _) = port(0, 0);
        {
            let mut m = m.lock().unwrap();
            m.say(b"ok upl");
            m.out.extend([0xB0, 0x07, 0x40, 0xF8]); // its MIDI out and clock in between
            m.say(b"oad Fuzz\r\nt=12.0 dsp=4");
            m.out.extend([0xF0, 0x7D, b'O', b'S', 0x02, b'0', 0xF8, b'.', b'5', 0xF7]); // real-time inside a frame
            m.out.extend([0xF0, 0x7E, 0x01, 0xF7]); // another SysEx
            m.say(b" nam=none\r\n");
        }
        let mut got = Vec::new();
        let mut buf = [0u8; 7];
        loop {
            match p.read(&mut buf) {
                Ok(n) => got.extend(&buf[..n]),
                Err(e) if e.kind() == ErrorKind::TimedOut => break,
                Err(e) => panic!("{e}"),
            }
        }
        assert_eq!(String::from_utf8(got).unwrap(), "ok upload Fuzz\r\nt=12.0 dsp=40.5 nam=none\r\n");
        m.lock().unwrap().gone = true;
        assert_eq!(p.read(&mut buf).unwrap(), 0, "a lost link reads as unplugged");
        assert!(p.write(b"x").is_err());
    }

    /// Everything the port has to read now.
    fn read_all(p: &mut impl Read) -> String {
        let mut got = Vec::new();
        let mut buf = [0u8; 64];
        loop {
            match p.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => got.extend(&buf[..n]),
                Err(e) if e.kind() == ErrorKind::TimedOut => break,
                Err(e) => panic!("{e}"),
            }
        }
        String::from_utf8(got).unwrap()
    }

    fn v50(lines: usize, set: impl FnOnce(&mut FakeModule)) -> (TunnelPort<Fake>, Arc<Mutex<FakeModule>>, String) {
        let (mut p, m, _) = port(0, 0);
        let mut all = String::new();
        {
            let mut m = m.lock().unwrap();
            (m.numbered, m.answers_sync) = (true, true);
            set(&mut m);
        }
        p.start().unwrap();
        assert_eq!(p.sync_state(), Sync::Numbered);
        {
            let mut m = m.lock().unwrap();
            for i in 0..lines {
                let l = format!("line {i}\r\n");
                m.say(l.as_bytes());
                all += &l;
            }
        }
        (p, m, all)
    }

    #[test]
    fn numbered_text_in_order() {
        let (mut p, m, all) = v50(10, |_| {});
        assert_eq!(read_all(&mut p), all);
        assert!(m.lock().unwrap().asked.is_empty());
        let c = fletcher([3, b'o', b'k']);
        assert_eq!(parse(&[0xF0, 0x7D, b'O', b'S', 0x06, 3, b'o', b'k', c.0, c.1, 0xF7]), Some(Inbound::Numbered { seq: 3, text: b"ok", ok: true }));
        assert_eq!(parse(&[0xF0, 0x7D, b'O', b'S', 0x06, 3, b'o', b'k', c.0, c.1 ^ 1, 0xF7]), Some(Inbound::Numbered { seq: 3, text: b"ok", ok: false }));
        assert_eq!(parse(&[0xF0, 0x7D, b'O', b'S', 0x08, 9, 0xF7]), Some(Inbound::Gone(9)));
    }

    #[test]
    fn a_lost_frame_is_asked_for_again() {
        // lost: frame 3, and the first one sent again too; the frames after it, queued before the 07, come first
        let (mut p, m, all) = v50(10, |m| m.drop = vec![3, 3]);
        assert_eq!(read_all(&mut p), all, "each line once, in order");
        // asked at once, then again when the resend's own first frame was missing (the stream started over at 4)
        assert_eq!(m.lock().unwrap().asked, [3, 3]);
    }

    #[test]
    fn a_damaged_frame_is_asked_for_again() {
        let (mut p, m, all) = v50(8, |m| m.corrupt = vec![4]);
        assert_eq!(read_all(&mut p), all);
        assert_eq!(m.lock().unwrap().asked, [4]);
    }

    fn v133(lines: usize, set: impl FnOnce(&mut FakeModule)) -> (TunnelPort<Fake>, Arc<Mutex<FakeModule>>, String) {
        v50(lines, |m| {
            m.picks = true;
            set(m)
        })
    }

    #[test]
    fn build_133_a_damaged_or_lost_frame_is_asked_for_alone() {
        let (mut p, m, all) = v133(12, |m| {
            m.corrupt = vec![3, 9];
            m.drop = vec![6];
        });
        assert_eq!(read_all(&mut p), all, "in order, whole");
        let m = m.lock().unwrap();
        assert!(m.asked.is_empty(), "no 07: {:?}", m.asked);
        assert_eq!(m.picked, [3, 6, 9]);
    }

    #[test]
    fn build_133_a_damaged_last_frame_is_asked_for_too() {
        let (mut p, m, all) = v133(5, |m| m.corrupt = vec![4]);
        assert_eq!(read_all(&mut p), all);
        assert_eq!(m.lock().unwrap().picked, [4]);
    }

    #[test]
    fn build_133_older_pedal_still_gets_07() {
        let (mut p, m, all) = v50(8, |m| m.corrupt = vec![4]);
        assert_eq!(read_all(&mut p), all);
        let m = m.lock().unwrap();
        assert_eq!((m.asked.as_slice(), m.picked.as_slice()), (&[4u8][..], &[][..]));
    }

    #[test]
    fn picker_holds_frames_after_a_gap_and_gives_up_to_07() {
        let t = Instant::now();
        let ms = |n: u64| t + Duration::from_millis(n);
        let mut p = Picker::at(10);
        assert_eq!(p.frame(10, true, b"a", ms(0)), (b"a".to_vec(), vec![]));
        assert_eq!(p.frame(12, true, b"c", ms(10)), (vec![], vec![Ask::One(11)]), "11 missing: asked alone");
        assert_eq!(p.frame(13, true, b"d", ms(20)), (vec![], vec![]), "held; 11 asked a moment ago");
        assert_eq!(p.held(), 2);
        assert_eq!(p.tick(ms(500)), vec![], "not yet: it may be on its way");
        assert_eq!(p.tick(ms(1100)), vec![Ask::One(11)], "asked again");
        assert_eq!(p.frame(11, true, b"b", ms(1200)), (b"bcd".to_vec(), vec![]), "the gap filled: all three, in order");
        assert_eq!(p.frame(127, true, b"old", ms(1300)), (vec![], vec![]), "a copy");
        assert_eq!(p.frame(16, true, b"g", ms(1400)), (vec![], vec![Ask::One(14), Ask::One(15)]));
        assert_eq!(p.tick(ms(4500)), vec![Ask::From(14)], "3 s without filling: everything from it");
        p.gone(40);
        assert_eq!(p.frame(40, true, b"x", ms(4600)), (b"x".to_vec(), vec![]));
        assert_eq!(p.tick(ms(9000)), vec![]);
    }

    #[test]
    fn copies_are_ignored() {
        let (mut p, m, all) = v50(8, |m| m.drop = vec![2]);
        assert_eq!(read_all(&mut p), all);
        {
            // a copy of frames already taken (still queued when the 07 came): nothing new, nothing asked
            let mut m = m.lock().unwrap();
            let (f2, f6) = (m.hist[2].clone(), m.hist[6].clone());
            m.out.extend(f6);
            m.out.extend(f2);
        }
        assert_eq!(read_all(&mut p), "");
        m.lock().unwrap().say(b"next\r\n");
        assert_eq!(read_all(&mut p), "next\r\n");
        assert_eq!(m.lock().unwrap().asked, [2]);
    }

    #[test]
    fn text_no_longer_kept_is_skipped() {
        let (mut p, m, _) = port(0, 0);
        {
            let mut m = m.lock().unwrap();
            (m.numbered, m.answers_sync) = (true, true);
        }
        p.start().unwrap();
        {
            let mut m = m.lock().unwrap();
            m.keep = 1;
            m.drop = vec![1];
            for t in ["one\r\nAA", "BB\r\nCC", "DD\r\nfour\r\n", "five\r\n"] {
                m.say(t.as_bytes());
            }
        }
        // 1 lost, 2 and 3 ahead, 1 asked for, gone: 08 "on from 4"; the cut line (AA…) is dropped whole
        assert_eq!(read_all(&mut p), "one\r\n");
        assert_eq!(m.lock().unwrap().asked, [1]);
        m.lock().unwrap().say(b"EE\r\nsix\r\n");
        assert_eq!(read_all(&mut p), "six\r\n");
    }

    #[test]
    fn sync_then_numbered_text() {
        // the pedal numbering on from 40 (no new connection reported), with frames from before still queued
        let (mut p, m, _) = port(0, 0);
        {
            let mut m = m.lock().unwrap();
            (m.numbered, m.answers_sync, m.base) = (true, true, 40);
            m.say(b"stale status\r\n");
            m.say(b"ok stale reply\r\n");
        }
        p.start().unwrap();
        assert_eq!(p.sync_state(), Sync::Numbered);
        m.lock().unwrap().say(b"ok help\r\n");
        m.lock().unwrap().say(b"t=1.0 dsp=3\r\n");
        assert_eq!(read_all(&mut p), "ok help\r\nt=1.0 dsp=3\r\n", "frames before the answer are older: dropped");
        let m = m.lock().unwrap();
        assert_eq!((m.syncs, m.asked.len()), (1, 0));
        assert_eq!(control(SYNC, 1), [0xF0, 0x7D, b'O', b'S', 0x09, 1, 0xF7]);
    }

    #[test]
    fn a_lost_sync_answer_means_another_sync() {
        let (mut p, m, _) = port(0, 0);
        {
            let mut m = m.lock().unwrap();
            (m.numbered, m.answers_sync, m.base, m.lose_answers) = (true, true, 100, 1);
            m.say(b"stale\r\n");
        }
        p.start().unwrap();
        assert_eq!(p.sync_state(), Sync::Numbered);
        assert_eq!(m.lock().unwrap().syncs, 2);
        m.lock().unwrap().say(b"ok\r\n");
        assert_eq!(read_all(&mut p), "ok\r\n");
    }

    #[test]
    fn no_sync_answer_falls_back() {
        // v49: unnumbered text, no answer to 09
        let (mut p, m, _) = port(0, 0);
        p.start().unwrap();
        assert_eq!(p.sync_state(), Sync::Unsynced);
        assert_eq!(m.lock().unwrap().syncs, SYNC_TRIES as usize);
        m.lock().unwrap().say(b"ok help\r\n");
        assert_eq!(read_all(&mut p), "ok help\r\n");
        // v50 (numbered, no sync): numbered from the first good frame, still asking for lost ones
        let (mut p, m, _) = port(0, 0);
        {
            let mut m = m.lock().unwrap();
            (m.numbered, m.base, m.drop) = (true, 40, vec![1]);
        }
        p.start().unwrap();
        assert_eq!(p.sync_state(), Sync::Unsynced);
        for l in ["a\r\n", "b\r\n", "c\r\n"] {
            m.lock().unwrap().say(l.as_bytes());
        }
        assert_eq!(read_all(&mut p), "a\r\nb\r\nc\r\n");
        assert_eq!(m.lock().unwrap().asked, [41]);
    }

    #[test]
    fn numbers_wrap() {
        // 127 and 0 lost, and the first resend of 127
        let (mut p, m, all) = v50(140, |m| m.drop = vec![127, 128, 127]);
        assert_eq!(read_all(&mut p), all);
        assert_eq!(m.lock().unwrap().asked, [127, 127]);
    }

    #[test]
    fn asking_again_over_time() {
        let t0 = Instant::now();
        let ms = |n: u64| t0 + Duration::from_millis(n);
        let mut s = Sequencer::default();
        assert_eq!(s.frame(0, true, ms(0)), (true, None));
        assert_eq!(s.frame(2, true, ms(10)), (false, Some(1)), "a gap: ask at once");
        assert_eq!(s.frame(3, true, ms(20)), (false, None), "frames queued before the 07: not again");
        assert_eq!(s.tick(ms(500)), None);
        assert_eq!(s.frame(5, true, ms(600)), (false, Some(1)), "the stream started over without 1");
        assert_eq!(s.frame(6, true, ms(700)), (false, None));
        assert_eq!(s.tick(ms(1500)), None, "frames still coming");
        assert_eq!(s.tick(ms(1700)), Some(1), "a second of nothing");
        assert_eq!(s.frame(9, false, ms(1800)), (false, None), "damaged, but asked 100 ms ago");
        assert_eq!(s.tick(ms(2700)), None);
        assert_eq!(s.tick(ms(2850)), Some(1), "a second of nothing again");
        for (seq, at) in [(8, 3500), (9, 4300), (10, 5100), (11, 5800)] {
            assert_eq!(s.frame(seq, true, ms(at)), (false, None), "{seq}: frames in a run");
        }
        assert_eq!(s.tick(ms(5800)), None);
        assert_eq!(s.tick(ms(5900)), Some(1), "every 3 s anyway");
        assert_eq!(s.frame(1, true, ms(6000)), (true, None));
        assert_eq!(s.frame(0, true, ms(6100)), (false, None), "a copy");
        assert_eq!(s.tick(ms(8000)), None);
        assert_eq!(s.tick(ms(8200)), Some(2), "only copies for 2 s");
        s.gone(40);
        assert_eq!(s.frame(40, true, ms(8300)), (true, None));
    }

    #[test]
    fn credits() {
        let c = |n: u32| match parse(&[0xF0, 0x7D, b'O', b'S', 0x05, (n & 127) as u8, (n >> 7 & 127) as u8, (n >> 14 & 127) as u8, 0xF7]) {
            Some(Inbound::Credit(c)) => Some(c),
            _ => None,
        };
        assert_eq!(c(256), Some(256));
        assert_eq!(c(0x1F_FF00), Some(0x1F_FF00));
        assert_eq!(parse(&[0xF0, 0x7D, b'O', b'S', 0x05, 1, 0xF7]), None);
        assert_eq!(parse(&[0xF0, 0x7D, b'O', b'X', 0x02, 1, 0xF7]), None);

        let mut p = Pacer::default();
        p.sent(1000);
        assert_eq!(p.room(), 24);
        p.credit(256); // the pedal's first connection: its count is ours
        assert_eq!(p.outstanding(), 744);
        p.credit(512);
        assert_eq!(p.room(), 536);
        p.sent(800);
        assert_eq!(p.room(), 0);
        p.credit(1792);
        assert_eq!(p.outstanding(), 8);
        p.credit(2048); // never more than was sent
        assert_eq!(p.outstanding(), 0);

        // a pedal that counted before: the first credit is taken as 1 byte, later ones by their difference, across the wrap
        let mut p = Pacer::default();
        p.sent(600);
        p.credit(WRAP - 256);
        assert_eq!(p.outstanding(), 599);
        p.credit(0);
        p.credit(256);
        assert_eq!(p.outstanding(), 87);
    }

    #[test]
    fn uploads_are_paced_by_credits() {
        let data: Vec<u8> = (0..60_000u32).map(|i| (i * 7919 % 251) as u8).collect();
        // a pedal just started (its count at 0), one that has counted before (not a multiple of 256), and one at the wrap
        for used in [0, 1000, WRAP - 300] {
            let (mut p, m, sink) = port(used, 64);
            p.start().unwrap();
            write_all(&mut p, &data);
            while sink.lock().unwrap().len() < data.len() {
                let _ = p.read(&mut [0u8; 64]);
            }
            let m = m.lock().unwrap();
            assert_eq!(*sink.lock().unwrap(), data, "{used}");
            assert!(m.max_inflight as u64 <= WINDOW, "{} bytes waiting at the module", m.max_inflight);
            assert!(m.max_inflight >= 512, "the window is used: {}", m.max_inflight);
            assert!(p.pacer().outstanding() < 512);
        }
    }

    #[test]
    fn build_135_lost_or_damaged_commands_go_again() {
        let (mut p, m, sink) = port(0, 64);
        {
            let mut m = m.lock().unwrap();
            (m.numbered, m.answers_sync, m.picks, m.checks) = (true, true, true, true);
            m.lose_in = vec![1];
            m.damage_in = vec![3];
        }
        p.start().unwrap();
        let lines: Vec<String> = (0..6).map(|i| format!("cmd {i}\n")).collect();
        for l in &lines {
            write_all(&mut p, l.as_bytes());
        }
        let want = lines.concat().into_bytes();
        let t = Instant::now();
        while sink.lock().unwrap().len() < want.len() && t.elapsed() < Duration::from_secs(5) {
            let _ = p.read(&mut [0u8; 64]);
        }
        assert_eq!(String::from_utf8_lossy(&sink.lock().unwrap()), String::from_utf8_lossy(&want), "each once, in order");
        assert!(t.elapsed() >= RESEND_OUT, "sent again after waiting for the answer");
        let t = Instant::now();
        while !p.unanswered.is_empty() && t.elapsed() < Duration::from_secs(1) {
            let _ = p.read(&mut [0u8; 64]);
        }
        assert!(p.unanswered.is_empty(), "all answered");
    }

    #[test]
    fn build_137_frames_are_confirmed_and_held_back() {
        let (mut p, m, all) = v133(60, |m| {
            (m.checks, m.windows) = (true, true);
            m.corrupt = vec![10, 30];
        });
        assert_eq!(read_all(&mut p), all, "all, in order, once");
        let m = m.lock().unwrap();
        assert!(m.win_on && m.confirms >= 10, "{} confirmations", m.confirms);
        assert!(m.most_out <= 6, "at most 6 unconfirmed: {}", m.most_out);
    }

    #[test]
    fn build_137_a_lost_confirmation_goes_again() {
        // (confirmations every 3 frames, 6 out at most: losing the 2nd and 3rd leaves the pedal holding back)
        let t = Instant::now();
        let (mut p, m, all) = v133(60, |m| {
            (m.checks, m.windows) = (true, true);
            m.lose_confirms = vec![2, 3];
        });
        let mut got = String::new();
        while got.len() < all.len() && t.elapsed() < Duration::from_secs(2) {
            got += &read_all(&mut p);
        }
        assert_eq!(got, all);
        assert!(t.elapsed() < Duration::from_millis(900), "no wait for the pedal's 1 s: {:?}", t.elapsed());
        assert!(m.lock().unwrap().most_out <= 6);
    }

    #[test]
    fn a_silent_link_is_taken_as_lost() {
        let (p, m, _) = port(0, 0);
        let mut p = p.quiet_lost(Duration::from_millis(300));
        {
            let mut m = m.lock().unwrap();
            (m.numbered, m.answers_sync) = (true, true);
        }
        p.start().unwrap();
        m.lock().unwrap().say(b"t=1.0\r\n");
        assert_eq!(read_all(&mut p), "t=1.0\r\n");
        let t = Instant::now();
        let mut buf = [0u8; 16];
        let n = loop {
            match p.read(&mut buf) {
                Err(e) if e.kind() == ErrorKind::TimedOut && t.elapsed() < Duration::from_secs(2) => {}
                r => break r.unwrap(),
            }
        };
        assert_eq!(n, 0, "gone: the worker takes 0 as unplugged");
        assert!(t.elapsed() >= Duration::from_millis(250));
    }

    #[test]
    fn build_135_sync_flags() {
        let all = Inbound::Synced { seq: 5, picks: true, checks: true, controls: true, windows: true };
        assert_eq!(parse(&ctl(0x0A, &[5, 15])), Some(all));
        let none = Inbound::Synced { seq: 5, picks: false, checks: false, controls: false, windows: false };
        assert_eq!(parse(&[0xF0, 0x7D, b'O', b'S', 0x0A, 5, 0xF7]), Some(none));
        // build 136: what is whole
        assert!(whole(&ctl(0x0A, &[5, 7]), false));
        assert!(whole(&[0xF0, 0x7D, b'O', b'S', 0x0A, 5, 0xF7], false), "a pedal before build 133");
        assert!(!whole(&[0xF0, 0x7D, b'O', b'S', 0x0A, 0x25, 0x2E, 0x39, 0xF7], false), "seen: spliced");
        assert!(!whole(&[0xF0, 0x7D, b'O', b'S', 0x0A, 5, 0x03, 0xF7], false), "builds 133-135: not taken");
        assert!(whole(&ctl(0x0D, &[9]), true) && whole(&ctl(0x05, &[1, 2, 0]), true) && whole(&ctl(0x08, &[3]), true));
        assert!(!whole(&[0xF0, 0x7D, b'O', b'S', 0x0D, 9, 0xF7], true), "no check byte");
        let mut bad = ctl(0x0D, &[9]);
        bad[5] = 10;
        assert!(!whole(&bad, true), "another seq: the check doesn't match");
        assert!(whole(&[0xF0, 0x7D, b'O', b'S', 0x05, 1, 2, 0, 0xF7], false), "unchecked pedal: as before");
        assert_eq!(parse(&ctl(0x0D, &[9])), Some(Inbound::Taken(9)));
        let f = checked_frame(3, b"ok\n");
        let n = f.len();
        assert_eq!((f[4], f[5], f[n - 1]), (0x0C, 3, 0xF7));
        assert_eq!(fletcher(f[5..n - 3].iter().copied()), (f[n - 3], f[n - 2]));
    }

    #[test]
    fn short_commands_never_wait() {
        let (mut p, m, _) = port(0, 0); // a pedal taking nothing
        for _ in 0..20 {
            assert_eq!(p.write(b"drive 0.5\n").unwrap(), 10);
        }
        assert_eq!(m.lock().unwrap().frames, 20);
        // filling the window: a write then waits, and gives up for the caller to try again
        let big = vec![b'x'; 1000];
        for _ in 0..3 {
            assert_eq!(p.write(&big).unwrap(), FRAME_RAW);
        }
        let t = Instant::now();
        assert_eq!(p.write(&big).unwrap_err().kind(), ErrorKind::TimedOut);
        assert!(t.elapsed() >= WRITE_WAIT);
        assert_eq!(p.write(b"x\n").unwrap(), 2, "a short line still fits");
    }
}
