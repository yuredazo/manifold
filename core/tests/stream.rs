use manifold_protocol::stream::{RateControl, RetransmitStore};
use manifold_protocol::video::{Frame, split};

const SECOND: i64 = 1_000_000_000;

fn clean(control: &mut RateControl, now: i64) -> Option<u32> {
    control.on_report(400, 0, 0, now)
}

fn lossy(control: &mut RateControl, lost_frames: u16, now: i64) -> Option<u32> {
    control.on_report(400, 0, lost_frames, now)
}

fn fragments(size: usize) -> Vec<Vec<u8>> {
    split(&Frame { id: 1, timestamp: 0, keyframe: false, encoded: vec![0; size] })
}

#[test]
fn it_starts_at_what_the_receiver_asked_for() {
    assert_eq!(RateControl::new(200, 4_000).kbps, 4_000);
}

#[test]
fn a_frame_lost_for_good_makes_it_back_off() {
    assert_eq!(lossy(&mut RateControl::new(200, 4_000), 1, 0), Some(3_400));
}

#[test]
fn it_backs_off_at_most_once_a_second() {
    let mut control = RateControl::new(200, 4_000);
    lossy(&mut control, 1, 0);
    assert_eq!(lossy(&mut control, 1, SECOND / 2), None);
    assert_eq!(lossy(&mut control, 1, SECOND), Some(2_890));
}

#[test]
fn it_never_goes_below_the_floor() {
    let mut control = RateControl::new(500, 600);
    for i in 0..10 {
        lossy(&mut control, 3, i * 2 * SECOND);
    }
    assert_eq!(control.kbps, 500);
}

#[test]
fn pieces_that_were_lost_and_recovered_are_not_a_reason_to_back_off() {
    let mut control = RateControl::new(200, 4_000);
    for i in 0..20 {
        assert_eq!(control.on_report(380, 20, 0, i * SECOND), None);
    }
}

#[test]
fn it_raises_the_bitrate_after_a_few_clean_reports_and_never_past_the_ask() {
    let mut control = RateControl::new(200, 4_000);
    lossy(&mut control, 1, 0);
    let after_back_off = control.kbps;
    let mut now = SECOND;
    for _ in 0..6 {
        clean(&mut control, now);
        now += SECOND / 2;
    }
    assert!(control.kbps > after_back_off, "{} after the back-off to {after_back_off}", control.kbps);
    for _ in 0..400 {
        clean(&mut control, now);
        now += SECOND / 2;
    }
    assert_eq!(control.kbps, 4_000);
}

#[test]
fn a_loss_in_the_middle_of_a_clean_stretch_starts_the_count_again() {
    let mut control = RateControl::new(200, 4_000);
    lossy(&mut control, 1, 0);
    let after_back_off = control.kbps;
    clean(&mut control, 2 * SECOND);
    clean(&mut control, 3 * SECOND);
    lossy(&mut control, 1, 4 * SECOND);
    let backed_off_again = control.kbps;
    clean(&mut control, 5 * SECOND);
    assert!(backed_off_again < after_back_off);
    assert_eq!(control.kbps, backed_off_again, "one clean report is not enough to raise it");
}

#[test]
fn the_requested_fragments_come_back_unchanged() {
    let mut store = RetransmitStore::default();
    let kept = fragments(10_000);
    store.remember(1, kept.clone(), 0);
    assert_eq!(store.fragments(1, &[0, 2]), [kept[0].clone(), kept[2].clone()]);
}

#[test]
fn no_indexes_means_the_whole_frame() {
    let mut store = RetransmitStore::default();
    let kept = fragments(10_000);
    store.remember(1, kept.clone(), 0);
    assert_eq!(store.fragments(1, &[]).len(), kept.len());
}

#[test]
fn a_frame_that_was_never_kept_or_is_out_of_range_gives_nothing() {
    let mut store = RetransmitStore::default();
    store.remember(1, fragments(3_000), 0);
    assert!(store.fragments(2, &[]).is_empty());
    assert!(store.fragments(1, &[99]).is_empty());
}

#[test]
fn a_frame_is_answered_at_most_six_times() {
    let mut store = RetransmitStore::default();
    store.remember(1, fragments(3_000), 0);
    assert_eq!((0..10).filter(|_| !store.fragments(1, &[]).is_empty()).count(), 6);
}

#[test]
fn old_frames_are_forgotten() {
    let mut store = RetransmitStore::default();
    store.keep_for = SECOND;
    store.remember(1, fragments(3_000), 0);
    store.remember(2, fragments(3_000), 2 * SECOND);
    assert!(store.fragments(1, &[]).is_empty());
    assert!(!store.fragments(2, &[]).is_empty());
}

#[test]
fn the_oldest_frames_go_first_when_the_store_is_full() {
    let mut store = RetransmitStore::default();
    store.keep_bytes = 25_000;
    for id in 1..=4 {
        store.remember(id, fragments(10_000), id as i64);
    }
    assert!(store.fragments(1, &[]).is_empty());
    assert!(store.fragments(2, &[]).is_empty());
    assert!(!store.fragments(4, &[]).is_empty());
}
