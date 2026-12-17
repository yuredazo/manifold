use std::collections::{HashMap, VecDeque};

pub const HEADER_LENGTH: usize = 6;
pub const ADTS_HEADER: usize = 7;
// 1024 samples at 48 kHz, on the 90 kHz clock.
pub const CHUNK_TICKS: i32 = 1920;
const HALF_CHUNK: i32 = CHUNK_TICKS / 2;
// A sender that was silent for 100 ms starts a new timeline, so a longer step than this is not a loss.
const MAX_MISSING: i32 = 4;
const RESTARTED_TICKS: i32 = 90_000;
const MAX_HELD: usize = 64;
const KEPT_CHUNKS: usize = 48;
const MAX_ANSWERS: u32 = 6;
const UNKNOWN_RTT_MS: f64 = 20.0;
const MIN_HOLD_MS: f64 = 40.0;
const MAX_HOLD_MS: f64 = 80.0;
const MIN_ASK_EVERY_MS: f64 = 15.0;

// AAC-LC at 48 kHz in two channels is the only format, so it is not sent along.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct AudioPacket {
    pub stream_id: u16,
    pub timestamp: i32,
    pub frame: Vec<u8>,
}

pub fn encode(stream_id: u16, timestamp: i32, frame: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(HEADER_LENGTH + frame.len());
    out.extend_from_slice(&stream_id.to_be_bytes());
    out.extend_from_slice(&timestamp.to_be_bytes());
    out.extend_from_slice(frame);
    out
}

pub fn decode(payload: &[u8]) -> Option<AudioPacket> {
    if payload.len() <= HEADER_LENGTH {
        return None;
    }
    Some(AudioPacket {
        stream_id: u16::from_be_bytes([payload[0], payload[1]]),
        timestamp: i32::from_be_bytes(payload[2..6].try_into().ok()?),
        frame: payload[HEADER_LENGTH..].to_vec(),
    })
}

struct Held {
    timestamp: i32,
    frame: Vec<u8>,
    since: i64,
}

#[derive(Default)]
pub struct Repaired {
    pub ready: Vec<(i32, Vec<u8>)>,
    pub missing: Vec<i32>,
}

#[derive(Default)]
pub struct AudioRepair {
    next: Option<i32>,
    held: VecDeque<Held>,
    asked: HashMap<i32, i64>,
    pub heard_at: i64,
}

impl AudioRepair {
    pub fn add(&mut self, timestamp: i32, frame: Vec<u8>, now: i64) {
        self.heard_at = now;
        let ahead = timestamp.wrapping_sub(*self.next.get_or_insert(timestamp));
        if ahead < -RESTARTED_TICKS {
            self.held.clear();
            self.next = Some(timestamp);
        } else if ahead < -HALF_CHUNK {
            return;
        }
        let after = |held: &Held| timestamp.wrapping_sub(held.timestamp);
        if self.held.len() >= MAX_HELD || self.held.iter().any(|held| (-HALF_CHUNK..=HALF_CHUNK).contains(&after(held))) {
            return;
        }
        let at = self.held.iter().take_while(|held| after(held) > 0).count();
        self.held.insert(at, Held { timestamp, frame, since: now });
    }

    pub fn poll(&mut self, now: i64, rtt_ms: Option<f64>) -> Repaired {
        let mut repaired = Repaired::default();
        let Some(mut next) = self.next else { return repaired };
        let rtt = rtt_ms.unwrap_or(UNKNOWN_RTT_MS);
        // A link too slow to answer in time would only make the sound late.
        let hold = if rtt * 1.5 > MAX_HOLD_MS { 0 } else { (rtt * 4.0).clamp(MIN_HOLD_MS, MAX_HOLD_MS) as i64 };
        while let Some(first) = self.held.front() {
            if missing_before(first, next) > 0 && now - first.since < hold {
                break;
            }
            next = first.timestamp.wrapping_add(CHUNK_TICKS);
            repaired.ready.extend(self.held.pop_front().map(|first| (first.timestamp, first.frame)));
        }
        self.next = Some(next);
        self.asked.retain(|timestamp, _| timestamp.wrapping_sub(next) >= 0);
        let ask_every = (rtt * 1.3).max(MIN_ASK_EVERY_MS) as i64;
        for held in &self.held {
            for index in 0..missing_before(held, next) {
                let timestamp = next.wrapping_add(index * CHUNK_TICKS);
                if self.asked.get(&timestamp).is_none_or(|at| now - at >= ask_every) {
                    self.asked.insert(timestamp, now);
                    repaired.missing.push(timestamp);
                }
            }
            next = held.timestamp.wrapping_add(CHUNK_TICKS);
        }
        repaired
    }
}

fn missing_before(held: &Held, next: i32) -> i32 {
    let missing = held.timestamp.wrapping_sub(next).saturating_add(HALF_CHUNK) / CHUNK_TICKS;
    if missing > MAX_MISSING { 0 } else { missing }
}

struct Kept {
    timestamp: i32,
    frame: Vec<u8>,
    answered: u32,
}

#[derive(Default)]
pub struct SentAudio {
    chunks: VecDeque<Kept>,
    pub sent_at: i64,
}

impl SentAudio {
    pub fn remember(&mut self, timestamp: i32, frame: &[u8], now: i64) {
        self.sent_at = now;
        if self.chunks.len() == KEPT_CHUNKS {
            self.chunks.pop_front();
        }
        self.chunks.push_back(Kept { timestamp, frame: frame.to_vec(), answered: 0 });
    }

    // Receivers name a chunk by when it should have been made, which rounding puts a tick or two off.
    pub fn answer(&mut self, wanted: i32) -> Option<(i32, Vec<u8>)> {
        let kept = self.chunks.iter_mut().find(|kept| (-HALF_CHUNK..HALF_CHUNK).contains(&kept.timestamp.wrapping_sub(wanted)))?;
        if kept.answered >= MAX_ANSWERS {
            return None;
        }
        kept.answered += 1;
        Some((kept.timestamp, kept.frame.clone()))
    }
}
