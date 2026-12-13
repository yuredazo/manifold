use manifold_protocol::stream::{KeyframeRequests, RateControl, RetransmitStore};
use manifold_protocol::video::{Assembled, Frame, FrameBuffer, split};
use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};

const MS: i64 = 1_000_000;
const FRAME_INTERVAL: i64 = 33_333_333;
const KEYFRAME_TIMES: u32 = 5;

struct Link {
    loss_percent: f64,
    ask_for_lost_pieces: bool,
    seconds: u32,
    start_kbps: u32,
    adapt: bool,
    bottleneck_kbps: Option<i64>,
    queue_ms: f64,
    one_way_ms: f64,
    jitter_ms: f64,
    stall_every_ms: i64,
    stall_ms: i64,
    hold_ms: Option<i64>,
}

impl Default for Link {
    fn default() -> Self {
        Self {
            loss_percent: 0.0,
            ask_for_lost_pieces: true,
            seconds: 30,
            start_kbps: 1_500,
            adapt: false,
            bottleneck_kbps: None,
            queue_ms: 60.0,
            one_way_ms: 4.0,
            jitter_ms: 3.0,
            stall_every_ms: 0,
            stall_ms: 0,
            hold_ms: None,
        }
    }
}

struct Outcome {
    sent: usize,
    delivered_ids: Vec<i32>,
    latencies_ms: Vec<f64>,
    keyframe_requests: u32,
    final_kbps: u32,
}

impl Outcome {
    fn share(&self) -> f64 {
        self.delivered_ids.len() as f64 / self.sent as f64
    }

    fn share_from(&self, first_id: i32) -> f64 {
        self.delivered_ids.iter().filter(|id| **id >= first_id).count() as f64 / (self.sent as f64 - first_id as f64)
    }

    fn percentile(&self, p: f64) -> f64 {
        let mut sorted = self.latencies_ms.clone();
        sorted.sort_by(f64::total_cmp);
        sorted.get(((sorted.len().max(1) - 1) as f64 * p) as usize).copied().unwrap_or(f64::MAX)
    }
}

struct SplitMix(u64);

impl SplitMix {
    fn next_f64(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        ((z ^ (z >> 31)) >> 11) as f64 / (1u64 << 53) as f64
    }
}

#[derive(PartialEq, Eq, PartialOrd, Ord)]
enum Action {
    Capture(i32),
    Fragment(Vec<u8>),
    Poll,
    Nack(i32, Vec<u16>),
    KeyframeAsk,
    Report,
    ReportArrives(u16, u16, u16),
}

struct Simulation {
    link: Link,
    random: SplitMix,
    events: BinaryHeap<Reverse<(i64, u64, Action)>>,
    counter: u64,
    clock: i64,
    busy_until: i64,
    buffer: FrameBuffer,
    store: RetransmitStore,
    rate: RateControl,
    requests: KeyframeRequests,
    captured: HashMap<i32, i64>,
    delivered_ids: Vec<i32>,
    latencies_ms: Vec<f64>,
    keyframe_requests: u32,
    keyframe_wanted: bool,
    last_keyframe_sent: i64,
    fragments_seen: u32,
    resends_asked: u32,
    lost_seen: u64,
}

impl Simulation {
    fn at(&mut self, time: i64, action: Action) {
        self.events.push(Reverse((time, self.counter, action)));
        self.counter += 1;
    }

    fn travel(&mut self, bytes: usize, back: bool, action: Action) {
        if self.random.next_f64() * 100.0 < self.link.loss_percent {
            return;
        }
        let mut leaves = self.clock;
        if self.link.stall_every_ms > 0 {
            let into = self.clock % (self.link.stall_every_ms * MS);
            if into < self.link.stall_ms * MS {
                leaves = self.clock - into + self.link.stall_ms * MS;
            }
        }
        if let (Some(kbps), false) = (self.link.bottleneck_kbps, back) {
            let start = self.clock.max(self.busy_until);
            if (start - self.clock) as f64 / 1e6 > self.link.queue_ms {
                return;
            }
            self.busy_until = start + bytes as i64 * 8 * 1_000_000 / kbps;
            leaves = self.busy_until;
        }
        let delay = ((self.link.one_way_ms + self.random.next_f64() * self.link.jitter_ms) * MS as f64) as i64;
        self.at(leaves + delay, action);
    }

    fn deliver(&mut self, frames: Vec<Assembled>) {
        for assembled in frames {
            self.delivered_ids.push(assembled.frame.id);
            self.latencies_ms.push((self.clock - self.captured[&assembled.frame.id]) as f64 / 1e6);
        }
    }

    fn send_to_receiver(&mut self, fragments: Vec<Vec<u8>>) {
        for fragment in fragments {
            self.travel(fragment.len(), false, Action::Fragment(fragment));
        }
    }

    fn handle(&mut self, action: Action) {
        match action {
            Action::Capture(id) => {
                let key = std::mem::take(&mut self.keyframe_wanted) || id % 90 == 0;
                if key {
                    self.last_keyframe_sent = self.clock;
                }
                self.captured.insert(id, self.clock);
                let kbps = if self.link.adapt { self.rate.kbps } else { self.link.start_kbps };
                let average = kbps * 1000 / 8 / 30;
                let size = if key { average * KEYFRAME_TIMES } else { average };
                let fragments = split(&Frame { id, timestamp: (self.clock / 11_111) as i32, keyframe: key, encoded: vec![0; size as usize] });
                self.store.remember(id, fragments.clone(), self.clock);
                self.send_to_receiver(fragments);
            }
            Action::Fragment(fragment) => {
                self.fragments_seen += 1;
                let frames = self.buffer.add(&fragment, self.clock);
                self.deliver(frames);
            }
            Action::Poll => {
                let result = self.buffer.poll(self.clock);
                self.deliver(result.frames);
                for missing in result.missing {
                    self.resends_asked += if missing.indexes.is_empty() { 1 } else { missing.indexes.len() as u32 };
                    if self.link.ask_for_lost_pieces {
                        self.travel(30, true, Action::Nack(missing.frame_id, missing.indexes));
                    }
                }
                if self.requests.due(self.clock / MS, self.buffer.needs_keyframe, self.buffer.repairing_keyframe()) {
                    self.keyframe_requests += 1;
                    self.travel(30, true, Action::KeyframeAsk);
                }
            }
            Action::Nack(frame_id, indexes) => {
                let fragments = self.store.fragments(frame_id, &indexes);
                self.send_to_receiver(fragments);
            }
            Action::KeyframeAsk => {
                if self.clock - self.last_keyframe_sent >= 400 * MS {
                    self.keyframe_wanted = true;
                }
            }
            Action::Report => {
                let saturate = |value: u64| value.min(u16::MAX as u64) as u16;
                let report = Action::ReportArrives(saturate(self.fragments_seen as u64), saturate(self.resends_asked as u64), saturate(self.buffer.lost_frames - self.lost_seen));
                self.fragments_seen = 0;
                self.resends_asked = 0;
                self.lost_seen = self.buffer.lost_frames;
                self.travel(30, true, report);
            }
            Action::ReportArrives(fragments, resends, lost) => {
                self.rate.on_report(fragments, resends, lost, self.clock);
            }
        }
    }
}

fn run(link: Link) -> Outcome {
    let total = link.seconds as i32 * 30;
    let mut buffer = FrameBuffer::default();
    if let Some(hold) = link.hold_ms {
        buffer.max_wait = hold * MS;
    }
    let mut simulation = Simulation {
        random: SplitMix(42),
        events: BinaryHeap::new(),
        counter: 0,
        clock: 0,
        busy_until: 0,
        buffer,
        store: RetransmitStore::default(),
        rate: RateControl::new(200, link.start_kbps),
        requests: KeyframeRequests::default(),
        captured: HashMap::new(),
        delivered_ids: Vec::new(),
        latencies_ms: Vec::new(),
        keyframe_requests: 0,
        keyframe_wanted: true,
        last_keyframe_sent: -1_000 * MS,
        fragments_seen: 0,
        resends_asked: 0,
        lost_seen: 0,
        link,
    };
    for id in 0..total {
        simulation.at(id as i64 * FRAME_INTERVAL, Action::Capture(id));
    }
    let end = total as i64 * FRAME_INTERVAL + 500 * MS;
    for poll_at in (0..=end).step_by(2 * MS as usize) {
        simulation.at(poll_at, Action::Poll);
    }
    for report_at in (500 * MS..=end).step_by(500 * MS as usize) {
        simulation.at(report_at, Action::Report);
    }
    while let Some(Reverse((at, _, action))) = simulation.events.pop() {
        simulation.clock = at;
        simulation.handle(action);
    }
    Outcome {
        sent: total as usize,
        delivered_ids: simulation.delivered_ids,
        latencies_ms: simulation.latencies_ms,
        keyframe_requests: simulation.keyframe_requests,
        final_kbps: simulation.rate.kbps,
    }
}

#[test]
fn a_link_smaller_than_the_stream_is_not_flooded_with_keyframes() {
    let outcome = run(Link { seconds: 60, start_kbps: 3_500, bottleneck_kbps: Some(3_000), adapt: true, ..Link::default() });
    assert!(outcome.keyframe_requests <= 12, "keyframe requests {}", outcome.keyframe_requests);
    assert!(outcome.share() > 0.8, "delivered {}", outcome.share());
}

#[test]
fn a_keyframe_that_cuts_a_frame_in_two_is_ridden_out_rather_than_asked_again() {
    let outcome = run(Link { seconds: 60, start_kbps: 3_500, adapt: true, loss_percent: 2.0, stall_every_ms: 3_000, stall_ms: 300, ..Link::default() });
    assert!(outcome.keyframe_requests <= 4, "keyframe requests {}", outcome.keyframe_requests);
    assert!(outcome.share() > 0.98, "delivered {}", outcome.share());
}

#[test]
fn a_clean_link_delivers_every_frame_without_asking() {
    let outcome = run(Link::default());
    assert_eq!(outcome.share(), 1.0);
    assert!(outcome.percentile(0.95) < 12.0, "p95 {} ms", outcome.percentile(0.95));
    assert_eq!(outcome.keyframe_requests, 1, "only the first keyframe");
}

#[test]
fn asking_for_lost_pieces_keeps_the_video_going_where_giving_up_does_not() {
    let giving = run(Link { loss_percent: 2.0, ask_for_lost_pieces: false, ..Link::default() });
    let asking = run(Link { loss_percent: 2.0, ..Link::default() });
    assert!(giving.share() < 0.9, "without asking: {}", giving.share());
    assert!(asking.share() > 0.97, "with asking: {}", asking.share());
    assert!(asking.percentile(0.95) < 45.0, "p95 {} ms", asking.percentile(0.95));
}

#[test]
fn waiting_longer_rides_out_a_stall_that_shorter_waits_give_up_on() {
    let stalled = |hold| run(Link { loss_percent: 1.0, stall_every_ms: 1_500, stall_ms: 150, hold_ms: Some(hold), ..Link::default() });
    let (short, long) = (stalled(50), stalled(300));
    assert!(short.share() < long.share(), "50 ms: {}, 300 ms: {}", short.share(), long.share());
    assert!(long.share() > 0.975, "300 ms: {}", long.share());
    assert!(long.keyframe_requests <= 2, "keyframe requests {}", long.keyframe_requests);
}

#[test]
fn a_bad_link_still_gets_most_frames_through() {
    let asking = run(Link { loss_percent: 8.0, ..Link::default() });
    assert!(asking.share() > 0.85, "with asking: {}", asking.share());
}

#[test]
fn a_sender_that_backs_off_fits_a_stream_into_a_link_that_is_too_small() {
    let fixed = run(Link { seconds: 60, start_kbps: 6_000, bottleneck_kbps: Some(3_000), ..Link::default() });
    let adapting = run(Link { seconds: 60, start_kbps: 6_000, bottleneck_kbps: Some(3_000), adapt: true, ..Link::default() });
    assert!(fixed.share_from(900) < 0.5, "fixed: {}", fixed.share_from(900));
    assert!(adapting.share_from(900) > 0.9, "adapting: {}", adapting.share_from(900));
    // A keyframe is sent in one burst and the link's queue holds 22 KB, so the sender settles well under the link's size.
    assert!((500..=3_100).contains(&adapting.final_kbps), "settled at {}", adapting.final_kbps);
}
