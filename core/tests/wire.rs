mod common;

use manifold_protocol::audio;
use manifold_protocol::session::{Session, StreamKind, TYPE_DATA};
use manifold_protocol::wire::{Address, HandshakePacket, TYPE_HELLO, TYPE_PAIR, data_receiver, decode_handshake, encode_handshake};

#[test]
fn a_handshake_packet_keeps_every_field() {
    let packet = HandshakePacket { kind: TYPE_HELLO, step: 1, sender_index: -5, receiver_index: 77, message: vec![1, 2, 3] };
    assert_eq!(decode_handshake(&encode_handshake(&packet)), Some(packet));
}

#[test]
fn other_datagrams_are_not_handshakes() {
    assert_eq!(decode_handshake(&[]), None);
    assert_eq!(decode_handshake(&[0; 9]), None);
    assert_eq!(decode_handshake(&[0; 40]), None);
    let mut data = [1; 40];
    data[0] = TYPE_DATA;
    assert_eq!(decode_handshake(&data), None);
}

#[test]
fn the_receiver_of_a_data_packet_is_read_without_decrypting() {
    let (keys, _) = common::linked_keys();
    let datagram = Session::new(1, 4242, keys).seal(StreamKind::Control, &[1]);
    assert_eq!(data_receiver(&datagram), Some(4242));
    assert_eq!(data_receiver(&[0; 3]), None);
    let handshake = HandshakePacket { kind: TYPE_PAIR, step: 0, sender_index: 1, receiver_index: 0, message: vec![0; 20] };
    assert_eq!(data_receiver(&encode_handshake(&handshake)), None);
}

#[test]
fn addresses_typed_by_the_owner_are_parsed() {
    assert_eq!(Address::parse("192.168.1.23:47200", 1), Some(Address::new("192.168.1.23", 47200)));
    assert_eq!(Address::parse("  192.168.1.23  ", 9), Some(Address::new("192.168.1.23", 9)));
    assert_eq!(Address::parse("hub.example.com:5000", 1), Some(Address::new("hub.example.com", 5000)));
}

#[test]
fn unusable_addresses_are_refused() {
    for text in ["", "   ", ":4000", "host:", "host:abc", "host:0", "host:70000", "two words", "a:b:c", "host:-1"] {
        assert_eq!(Address::parse(text, 47200), None, "'{text}'");
    }
}

#[test]
fn only_private_addresses_count_as_local() {
    for (host, local) in [
        ("192.168.1.23", true),
        ("10.1.2.3", true),
        ("172.16.0.4", true),
        ("169.254.10.1", true),
        ("172.32.0.4", false),
        ("100.64.0.7", false),
        ("203.0.113.9", false),
        ("hub.example.com", false),
    ] {
        assert_eq!(Address::new(host, 47200).is_local(), local, "{host}");
    }
}

#[test]
fn an_audio_packet_survives_encoding() {
    let frame: Vec<u8> = (0..300).map(|i| i as u8).collect();
    let decoded = audio::decode(&audio::encode(65_535, -1_000, &frame)).unwrap();
    assert_eq!((decoded.stream_id, decoded.timestamp, decoded.frame), (65_535, -1_000, frame));
}

#[test]
fn an_audio_packet_without_a_frame_is_not_decoded() {
    assert_eq!(audio::decode(&[]), None);
    assert_eq!(audio::decode(&[0; audio::HEADER_LENGTH]), None);
}
