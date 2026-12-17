use manifold_protocol::audio::{AudioRepair, CHUNK_TICKS, SentAudio};

const RTT: Option<f64> = Some(6.0);

fn add(repair: &mut AudioRepair, chunks: &[i32], now: i64) -> (Vec<i32>, Vec<i32>) {
    for chunk in chunks {
        repair.add(chunk * CHUNK_TICKS, vec![1], now);
    }
    poll(repair, now, RTT)
}

fn poll(repair: &mut AudioRepair, now: i64, rtt: Option<f64>) -> (Vec<i32>, Vec<i32>) {
    let repaired = repair.poll(now, rtt);
    (repaired.ready.iter().map(|(timestamp, _)| timestamp / CHUNK_TICKS).collect(), repaired.missing.iter().map(|timestamp| timestamp / CHUNK_TICKS).collect())
}

#[test]
fn chunks_after_a_gap_wait_for_the_missing_ones() {
    let mut repair = AudioRepair::default();
    assert_eq!(add(&mut repair, &[0], 0), (vec![0], vec![]));
    assert_eq!(add(&mut repair, &[3], 64), (vec![], vec![1, 2]));
    assert_eq!(add(&mut repair, &[2], 70), (vec![], vec![]));
    assert_eq!(add(&mut repair, &[1], 72), (vec![1, 2, 3], vec![]));
}

#[test]
fn a_missing_chunk_is_asked_for_again_until_it_is_given_up() {
    let mut repair = AudioRepair::default();
    add(&mut repair, &[0, 2], 0);
    assert_eq!(poll(&mut repair, 10, RTT), (vec![], vec![]));
    assert_eq!(poll(&mut repair, 15, RTT), (vec![], vec![1]));
    assert_eq!(poll(&mut repair, 40, RTT), (vec![2], vec![]));
    assert_eq!(add(&mut repair, &[1, 3], 41), (vec![3], vec![]), "too late to play in order");
}

#[test]
fn a_repeated_chunk_is_played_once() {
    let mut repair = AudioRepair::default();
    assert_eq!(add(&mut repair, &[0, 0, 1, 1, 3, 3], 0), (vec![0, 1], vec![2]));
    assert_eq!(add(&mut repair, &[2, 2], 5), (vec![2, 3], vec![]));
}

#[test]
fn sound_that_starts_again_after_a_silence_is_not_held() {
    let mut repair = AudioRepair::default();
    add(&mut repair, &[100], 0);
    assert_eq!(add(&mut repair, &[106], 130), (vec![106], vec![]));
    assert_eq!(add(&mut repair, &[0], 150), (vec![0], vec![]), "a sender that started over");
}

#[test]
fn a_link_too_slow_to_answer_in_time_is_not_waited_for() {
    let mut repair = AudioRepair::default();
    add(&mut repair, &[0], 0);
    repair.add(2 * CHUNK_TICKS, vec![1], 42);
    assert_eq!(poll(&mut repair, 42, Some(120.0)), (vec![2], vec![]));
}

#[test]
fn the_clock_may_wrap_around() {
    let mut repair = AudioRepair::default();
    let start = i32::MAX - CHUNK_TICKS / 2;
    let chunk = |index: i32| start.wrapping_add(index * CHUNK_TICKS);
    for index in [0, 2, 1] {
        repair.add(chunk(index), vec![1], 0);
    }
    let ready: Vec<i32> = repair.poll(0, RTT).ready.iter().map(|(timestamp, _)| *timestamp).collect();
    assert_eq!(ready, [chunk(0), chunk(1), chunk(2)]);
}

#[test]
fn a_sender_keeps_about_a_second_and_answers_only_so_often() {
    let mut sent = SentAudio::default();
    for index in 0..60 {
        sent.remember(index * CHUNK_TICKS, &[index as u8], 0);
    }
    assert_eq!(sent.answer(11 * CHUNK_TICKS), None);
    assert_eq!(sent.answer(12 * CHUNK_TICKS + 2), Some((12 * CHUNK_TICKS, vec![12])));
    assert_eq!((0..10).filter(|_| sent.answer(59 * CHUNK_TICKS).is_some()).count(), 6);
}
