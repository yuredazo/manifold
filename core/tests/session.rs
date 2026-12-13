mod common;

use manifold_protocol::noise::TransportKeys;
use manifold_protocol::session::{MAX_DATAGRAM, MAX_PAYLOAD, ReplayWindow, Session, StreamKind};
use std::panic::{AssertUnwindSafe, catch_unwind};

#[test]
fn a_packet_arrives_intact_in_both_directions() {
    let (mut alice, mut bob) = common::linked_sessions();
    let to_bob = alice.seal(StreamKind::Video, b"frame");
    assert_eq!(bob.open(&to_bob), Some((StreamKind::Video, b"frame".to_vec())));
    let to_alice = bob.seal(StreamKind::Control, b"ack");
    assert_eq!(alice.open(&to_alice), Some((StreamKind::Control, b"ack".to_vec())));
}

#[test]
fn the_content_is_not_visible_on_the_wire() {
    let (mut alice, _) = common::linked_sessions();
    let datagram = alice.seal(StreamKind::Video, b"secret secret secret");
    assert!(!datagram.windows(6).any(|window| window == b"secret"));
}

#[test]
fn a_recorded_packet_cannot_be_played_again() {
    let (mut alice, mut bob) = common::linked_sessions();
    let datagram = alice.seal(StreamKind::Control, b"once");
    assert!(bob.open(&datagram).is_some());
    assert_eq!(bob.open(&datagram), None);
}

#[test]
fn any_changed_byte_is_rejected() {
    let (mut alice, mut bob) = common::linked_sessions();
    let datagram = alice.seal(StreamKind::Video, b"payload");
    for position in 0..datagram.len() {
        let mut tampered = datagram.clone();
        tampered[position] ^= 1;
        assert_eq!(bob.open(&tampered), None, "byte {position}");
    }
    assert!(bob.open(&datagram).is_some(), "the untouched packet still opens");
}

#[test]
fn a_packet_for_another_session_is_ignored() {
    let (mut first, _) = common::linked_sessions();
    let (_, mut second) = common::linked_sessions();
    assert_eq!(second.open(&first.seal(StreamKind::Control, b"x")), None);
}

#[test]
fn a_packet_cannot_be_turned_around_and_sent_back() {
    let (mut alice, _) = common::linked_sessions();
    let datagram = alice.seal(StreamKind::Control, b"x");
    assert_eq!(alice.open(&datagram), None);
}

#[test]
fn packets_may_arrive_out_of_order() {
    let (mut alice, mut bob) = common::linked_sessions();
    let sent: Vec<Vec<u8>> = (0..5u8).map(|i| alice.seal(StreamKind::Video, &[i])).collect();
    for i in [2, 0, 4, 1, 3] {
        assert_eq!(bob.open(&sent[i]), Some((StreamKind::Video, vec![i as u8])));
    }
}

#[test]
fn junk_and_short_datagrams_are_dropped() {
    let (_, mut bob) = common::linked_sessions();
    assert_eq!(bob.open(&[]), None);
    assert_eq!(bob.open(&[0; 5]), None);
    assert_eq!(bob.open(&[7; 200]), None);
}

#[test]
fn the_largest_payload_fits_in_one_datagram() {
    let (mut alice, mut bob) = common::linked_sessions();
    let payload: Vec<u8> = (0..MAX_PAYLOAD).map(|i| i as u8).collect();
    let datagram = alice.seal(StreamKind::Video, &payload);
    assert_eq!(datagram.len(), MAX_DATAGRAM);
    assert_eq!(bob.open(&datagram), Some((StreamKind::Video, payload)));
    let oversized = catch_unwind(AssertUnwindSafe(|| alice.seal(StreamKind::Video, &vec![0; MAX_PAYLOAD + 1])));
    assert!(oversized.is_err(), "an oversized payload must be refused");
}

#[test]
fn an_unknown_handshake_key_gives_no_shared_session() {
    let (mut alice, _) = common::linked_sessions();
    let mut stranger = Session::new(2, 1, TransportKeys { send: [1; 32], receive: [2; 32] });
    assert_eq!(stranger.open(&alice.seal(StreamKind::Control, b"x")), None);
}

#[test]
fn pairing_gives_both_sides_the_same_code_to_compare() {
    let (alice, bob) = common::handshake_pair();
    assert_eq!(alice.handshake_hash(), bob.handshake_hash());
    assert!(alice.complete() && bob.complete());
}

#[test]
fn a_new_counter_is_accepted_once_only() {
    let mut window = ReplayWindow::new(1024);
    assert!(window.accept(0));
    assert!(!window.accept(0));
    assert!(window.accept(1));
    assert!(!window.accept(1));
}

#[test]
fn an_older_counter_inside_the_window_is_accepted_once() {
    let mut window = ReplayWindow::new(64);
    assert!(window.accept(10));
    assert!(window.accept(7));
    assert!(!window.accept(7));
    assert!(window.accept(9));
}

#[test]
fn a_counter_older_than_the_window_is_refused() {
    let mut window = ReplayWindow::new(64);
    assert!(window.accept(100));
    assert!(!window.accept(36));
    assert!(window.accept(37));
}

#[test]
fn a_big_jump_forgets_everything_before() {
    let mut window = ReplayWindow::new(64);
    assert!(window.accept(5));
    assert!(window.accept(5 + 1000));
    assert!(!window.accept(5));
    assert!(!window.accept(5 + 1000));
}

#[test]
fn the_window_keeps_working_after_it_wraps_around() {
    let mut window = ReplayWindow::new(64);
    for counter in 0..500 {
        assert!(window.accept(counter), "counter {counter}");
    }
    for counter in 440..500 {
        assert!(!window.accept(counter), "replay of {counter}");
    }
    assert!(window.accept(500));
}
