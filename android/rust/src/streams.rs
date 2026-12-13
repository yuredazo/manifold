use manifold_protocol::stream::{KeyframeRequests, RateControl, RetransmitStore};
use manifold_protocol::video::{Assembled, FrameBuffer};

pub struct Sending {
    pub store: RetransmitStore,
    pub rate: RateControl,
}

impl Sending {
    pub fn new(min_kbps: u32, max_kbps: u32) -> Self {
        Self { store: RetransmitStore::default(), rate: RateControl::new(min_kbps, max_kbps) }
    }
}

#[derive(Default, PartialEq, Debug)]
pub struct Counts {
    pub fragments: u32,
    pub bytes: u64,
    pub resends: u32,
    pub lost: u32,
    pub keyframe_asked: bool,
}

pub struct Receiving {
    pub buffer: FrameBuffer,
    keyframes: KeyframeRequests,
    // Keyframes are asked for only while a decoder waits for pictures; a sound-only stream has none.
    decoding: bool,
    lost_seen: u64,
    pub frames: Vec<Assembled>,
    pub counts: Counts,
}

impl Receiving {
    pub fn new(decoding: bool) -> Self {
        Self { buffer: FrameBuffer::default(), keyframes: KeyframeRequests::default(), decoding, lost_seen: 0, frames: Vec::new(), counts: Counts::default() }
    }

    pub fn fragment(&mut self, fragment: &[u8], now_ns: i64) {
        self.counts.fragments += 1;
        self.counts.bytes += fragment.len() as u64;
        let frames = self.buffer.add(fragment, now_ns);
        self.take(frames);
    }

    pub fn poll(&mut self, now_ns: i64) -> Vec<(i32, Vec<u16>)> {
        let result = self.buffer.poll(now_ns);
        self.take(result.frames);
        result
            .missing
            .into_iter()
            .map(|missing| {
                self.counts.resends += if missing.indexes.is_empty() { 1 } else { missing.indexes.len() as u32 };
                (missing.frame_id, missing.indexes)
            })
            .collect()
    }

    pub fn keyframe_due(&mut self, now_ms: i64) -> bool {
        let due = self.decoding && self.keyframes.due(now_ms, self.buffer.needs_keyframe, self.buffer.repairing_keyframe());
        self.counts.keyframe_asked |= due;
        due
    }

    pub fn changed(&self) -> bool {
        !self.frames.is_empty() || self.counts != Counts::default()
    }

    fn take(&mut self, frames: Vec<Assembled>) {
        self.frames.extend(frames);
        let lost = self.buffer.lost_frames;
        self.counts.lost += (lost - self.lost_seen) as u32;
        self.lost_seen = lost;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manifold_protocol::video::{Frame, split};

    const MS: i64 = 1_000_000;

    fn frame(id: i32, keyframe: bool) -> Frame {
        Frame { id, timestamp: id * 3000, keyframe, encoded: vec![id as u8; 5_000] }
    }

    #[test]
    fn whole_frames_and_their_counts_come_out() {
        let mut stream = Receiving::new(true);
        let fragments = split(&frame(1, true));
        for fragment in &fragments {
            stream.fragment(fragment, 0);
        }
        assert_eq!(stream.frames.len(), 1);
        assert_eq!(stream.counts.fragments as usize, fragments.len());
        assert_eq!(stream.counts.bytes, fragments.iter().map(|it| it.len() as u64).sum::<u64>());
        assert_eq!(stream.counts.lost, 0);
    }

    #[test]
    fn a_missing_piece_is_asked_for_and_counted() {
        let mut stream = Receiving::new(true);
        for fragment in split(&frame(1, true)) {
            stream.fragment(&fragment, 0);
        }
        let fragments = split(&frame(2, false));
        for (index, fragment) in fragments.iter().enumerate() {
            if index != 1 {
                stream.fragment(fragment, 100 * MS);
            }
        }
        let asked = stream.poll(100 * MS + stream.buffer.reorder_wait);
        assert_eq!(asked, [(2, vec![1])]);
        assert_eq!(stream.counts.resends, 1);
    }

    #[test]
    fn frames_given_up_on_are_counted_as_lost() {
        let mut stream = Receiving::new(true);
        for fragment in split(&frame(1, true)) {
            stream.fragment(&fragment, 0);
        }
        stream.fragment(&split(&frame(2, false))[0], 0);
        stream.poll(stream.buffer.max_wait + 1);
        assert_eq!(stream.counts.lost, 1);
    }

    #[test]
    fn only_a_stream_with_a_decoder_asks_for_keyframes() {
        let mut picture = Receiving::new(true);
        let mut sound = Receiving::new(false);
        assert!(picture.keyframe_due(0));
        assert!(picture.counts.keyframe_asked);
        assert!(!sound.keyframe_due(0));
    }
}
