use manifold_protocol::session::MAX_PAYLOAD;
use manifold_protocol::video::{FrameBuffer, Frame, MAX_CHUNK, encode_packet, fragment_of, split, stream_of};

const MS: i64 = 1_000_000;

fn frame(id: i32, size: usize, keyframe: bool) -> Frame {
    let encoded = (0..size).map(|i| (i as i64 * 31 + id as i64) as u8).collect();
    Frame { id, timestamp: id.wrapping_mul(3000), keyframe, encoded }
}

fn feed(buffer: &mut FrameBuffer, frame: &Frame, now: i64) -> Vec<Frame> {
    split(frame).iter().flat_map(|fragment| buffer.add(fragment, now)).map(|assembled| assembled.frame).collect()
}

fn ids(frames: &[Frame]) -> Vec<i32> {
    frames.iter().map(|frame| frame.id).collect()
}

fn waiting_up_to(max_wait: i64) -> FrameBuffer {
    let mut buffer = FrameBuffer::default();
    buffer.max_wait = max_wait;
    buffer
}

fn patient() -> FrameBuffer {
    waiting_up_to(i64::MAX / 4)
}

fn first_fragment(frame: &Frame) -> Vec<u8> {
    split(frame).swap_remove(0)
}

#[test]
fn frames_of_every_size_come_back_identical() {
    for (index, size) in [0, 1, 100, MAX_CHUNK - 1, MAX_CHUNK, MAX_CHUNK + 1, 50_000, 300_000].into_iter().enumerate() {
        let original = frame(index as i32, size, true);
        assert_eq!(feed(&mut FrameBuffer::default(), &original, 0), [original], "size {size}");
    }
}

#[test]
fn every_fragment_fits_in_one_encrypted_packet() {
    assert!(split(&frame(1, 200_000, false)).iter().all(|fragment| fragment.len() <= MAX_PAYLOAD));
}

#[test]
fn fragments_may_arrive_in_any_order_and_twice() {
    let mut buffer = FrameBuffer::default();
    let original = frame(1, 10_000, true);
    let fragments = split(&original);
    let order = (0..fragments.len()).rev().chain([0, 1]);
    let rebuilt: Vec<Frame> = order.flat_map(|index| buffer.add(&fragments[index], 0)).map(|assembled| assembled.frame).collect();
    assert_eq!(rebuilt, [original]);
}

#[test]
fn the_time_a_frame_took_to_arrive_is_reported() {
    let mut buffer = FrameBuffer::default();
    let fragments = split(&frame(1, 5_000, true));
    let (last, rest) = fragments.split_last().unwrap();
    assert!(rest.iter().all(|fragment| buffer.add(fragment, 10 * MS).is_empty()));
    let done = buffer.add(last, 16 * MS);
    assert_eq!(done.len(), 1);
    assert_eq!(done[0].assembly_time, 6 * MS);
}

#[test]
fn nothing_is_handed_out_before_the_first_keyframe() {
    let mut buffer = FrameBuffer::default();
    assert!(buffer.needs_keyframe);
    assert!(feed(&mut buffer, &frame(1, 500, false), 0).is_empty());
    assert_eq!(feed(&mut buffer, &frame(2, 500, true), 0).len(), 1);
    assert!(!buffer.needs_keyframe);
}

#[test]
fn a_missing_fragment_is_asked_for_and_the_frame_goes_on_when_it_arrives() {
    let mut buffer = FrameBuffer::default();
    feed(&mut buffer, &frame(1, 5_000, true), 0);
    let fragments = split(&frame(2, 5_000, false));
    for (index, fragment) in fragments.iter().enumerate() {
        if index != 2 {
            buffer.add(fragment, 100 * MS);
        }
    }
    assert!(buffer.poll(101 * MS).missing.is_empty(), "too early to tell loss from reordering");
    let asked = buffer.poll(100 * MS + buffer.reorder_wait).missing;
    assert_eq!(asked.len(), 1);
    assert_eq!((asked[0].frame_id, asked[0].indexes.as_slice()), (2, &[2][..]));
    let delivered = buffer.add(&fragments[2], 110 * MS);
    assert_eq!(delivered.iter().map(|assembled| assembled.frame.id).collect::<Vec<_>>(), [2]);
    assert_eq!(buffer.lost_frames, 0);
}

#[test]
fn the_same_piece_is_asked_for_at_most_six_times() {
    let mut buffer = patient();
    buffer.add(&first_fragment(&frame(1, 5_000, false)), 0);
    let asked = (1..=40).filter(|i| !buffer.poll(i * 20 * MS).missing.is_empty()).count();
    assert_eq!(asked, 6);
}

#[test]
fn each_ask_waits_longer_than_the_one_before() {
    let mut buffer = patient();
    buffer.add(&first_fragment(&frame(1, 5_000, false)), 0);
    let asked_at: Vec<i64> = (1..=1_000).filter(|i| !buffer.poll(i * MS).missing.is_empty()).collect();
    let gaps: Vec<i64> = asked_at.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert_eq!(asked_at.len(), 6);
    assert!(gaps.windows(2).all(|pair| pair[1] >= 2 * pair[0] - 1), "gaps {gaps:?} ms");
}

#[test]
fn a_keyframe_is_asked_for_at_an_even_pace_and_more_often() {
    let mut buffer = patient();
    buffer.add(&first_fragment(&frame(1, 5_000, true)), 0);
    let asked_at: Vec<i64> = (1..=2_000).filter(|i| !buffer.poll(i * MS).missing.is_empty()).collect();
    let gaps: Vec<i64> = asked_at.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert_eq!(asked_at.len(), 14);
    assert!(gaps.iter().all(|gap| *gap == gaps[0]), "gaps {gaps:?} ms");
}

#[test]
fn a_keyframe_is_waited_for_longer_than_an_ordinary_frame() {
    let mut buffer = waiting_up_to(50 * MS);
    buffer.add(&first_fragment(&frame(1, 5_000, true)), 0);
    buffer.add(&first_fragment(&frame(2, 5_000, false)), 0);
    buffer.poll(200 * MS);
    assert_eq!(buffer.lost_frames, 0, "the keyframe is still waited for");
    assert!(buffer.repairing_keyframe());
    buffer.poll(1_600 * MS);
    assert!(buffer.lost_frames >= 1, "after its longer wait it is given up on");
}

#[test]
fn a_picture_waiting_for_a_keyframe_skips_what_comes_before_it() {
    let mut buffer = FrameBuffer::default();
    feed(&mut buffer, &frame(1, 500, true), 0);
    let blocked = split(&frame(2, 5_000, false));
    for fragment in &blocked[..blocked.len() - 1] {
        buffer.add(fragment, 0);
    }
    buffer.needs_keyframe = true;
    let mut released: Vec<Frame> = split(&frame(4, 500, true)).iter().flat_map(|fragment| buffer.add(fragment, MS)).map(|assembled| assembled.frame).collect();
    released.extend(buffer.poll(2 * MS).frames.into_iter().map(|assembled| assembled.frame));
    assert_eq!(ids(&released), [4]);
    assert_eq!(buffer.lost_frames, 2);
}

#[test]
fn later_frames_wait_behind_an_incomplete_one_and_are_released_in_order() {
    let mut buffer = FrameBuffer::default();
    feed(&mut buffer, &frame(1, 500, true), 0);
    let blocked = split(&frame(2, 5_000, false));
    for fragment in &blocked[..blocked.len() - 1] {
        buffer.add(fragment, 0);
    }
    assert!(feed(&mut buffer, &frame(3, 500, false), 5 * MS).is_empty(), "frame 3 is whole but frame 2 comes first");
    let released: Vec<i32> = buffer.add(blocked.last().unwrap(), 8 * MS).iter().map(|assembled| assembled.frame.id).collect();
    assert_eq!(released, [2, 3]);
}

#[test]
fn a_whole_frame_that_never_arrived_is_asked_for_as_a_whole() {
    let mut buffer = FrameBuffer::default();
    feed(&mut buffer, &frame(1, 500, true), 0);
    feed(&mut buffer, &frame(2, 500, false), 0);
    feed(&mut buffer, &frame(4, 500, false), 100 * MS);
    let asked = buffer.poll(100 * MS + buffer.reorder_wait).missing;
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].frame_id, 3);
    assert!(asked[0].indexes.is_empty());
}

#[test]
fn a_frame_that_never_completes_is_given_up_and_the_next_keyframe_is_waited_for() {
    let mut buffer = FrameBuffer::default();
    feed(&mut buffer, &frame(1, 5_000, true), 0);
    feed(&mut buffer, &frame(2, 5_000, false), 0);
    for (index, fragment) in split(&frame(3, 5_000, false)).iter().enumerate() {
        if index != 2 {
            buffer.add(fragment, 0);
        }
    }
    feed(&mut buffer, &frame(4, 5_000, false), 10 * MS);
    let result = buffer.poll(buffer.max_wait + 1);
    assert!(result.frames.is_empty(), "frame 4 is a delta frame that cannot be decoded without frame 3");
    assert_eq!(buffer.lost_frames, 1);
    assert!(buffer.needs_keyframe);
    let max_wait = buffer.max_wait;
    assert_eq!(ids(&feed(&mut buffer, &frame(5, 5_000, true), max_wait + 2 * MS)), [5]);
    assert!(!buffer.needs_keyframe);
    assert_eq!(ids(&feed(&mut buffer, &frame(6, 5_000, false), max_wait + 3 * MS)), [6]);
}

#[test]
fn a_late_fragment_of_an_old_frame_is_ignored() {
    let mut buffer = FrameBuffer::default();
    let old = first_fragment(&frame(1, 5_000, true));
    feed(&mut buffer, &frame(2, 5_000, true), 0);
    assert!(buffer.add(&old, 0).is_empty());
    assert_eq!(buffer.lost_frames, 0);
}

#[test]
fn malformed_fragments_are_dropped() {
    let mut buffer = FrameBuffer::default();
    let good = first_fragment(&frame(1, 5_000, true));
    let changed = |at: usize, value: [u8; 2]| {
        let mut bytes = good.clone();
        bytes[at..at + 2].copy_from_slice(&value);
        bytes
    };
    assert!(buffer.add(&[0; 3], 0).is_empty());
    assert!(buffer.add(&changed(11, [0, 0]), 0).is_empty());
    assert!(buffer.add(&changed(9, [0x7F, 0x7F]), 0).is_empty());
    assert!(buffer.add(&changed(11, [0x7F, 0x7F]), 0).is_empty());
}

#[test]
fn frame_ids_keep_working_when_they_wrap_around() {
    let mut buffer = FrameBuffer::default();
    assert_eq!(feed(&mut buffer, &frame(i32::MAX - 1, 100, true), 0).len(), 1);
    assert_eq!(feed(&mut buffer, &frame(i32::MAX, 100, false), 0).len(), 1);
    assert_eq!(feed(&mut buffer, &frame(i32::MIN, 100, false), 0).len(), 1);
    assert_eq!(buffer.lost_frames, 0);
}

#[test]
fn a_jump_far_ahead_starts_over_and_counts_what_was_waiting() {
    let mut buffer = FrameBuffer::default();
    feed(&mut buffer, &frame(1, 500, true), 0);
    feed(&mut buffer, &frame(3, 500, false), 0);
    feed(&mut buffer, &frame(1_000, 500, true), MS);
    assert_eq!(buffer.lost_frames, 1, "the frame that was waiting behind the gap");
    assert!(!buffer.needs_keyframe);
}

#[test]
fn the_stream_id_travels_with_the_fragment_and_still_fits_one_packet() {
    let fragment = first_fragment(&frame(1, 500_000, true));
    let packet = encode_packet(54_321, &fragment);
    assert!(packet.len() <= MAX_PAYLOAD);
    assert_eq!(stream_of(&packet), Some(54_321));
    assert_eq!(fragment_of(&packet), fragment);
}

#[test]
fn a_video_packet_without_a_fragment_has_no_stream() {
    assert_eq!(stream_of(&[]), None);
    assert_eq!(stream_of(&[0; 2]), None);
}

#[test]
fn a_decoder_that_fell_behind_makes_the_buffer_wait_for_a_keyframe() {
    let mut buffer = FrameBuffer::default();
    assert_eq!(feed(&mut buffer, &frame(1, 500, true), 0).len(), 1);
    assert!(!buffer.needs_keyframe);
    buffer.needs_keyframe = true;
    assert!(feed(&mut buffer, &frame(2, 500, false), 0).is_empty(), "a delta frame is no use now");
    assert_eq!(feed(&mut buffer, &frame(3, 500, true), 0).len(), 1);
    assert!(!buffer.needs_keyframe);
}
