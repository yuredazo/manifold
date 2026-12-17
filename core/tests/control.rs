use manifold_protocol::control::{Control, Decoded, FeedInfo, MAX_ADDRESSES, MAX_FEEDS, MAX_NACK_CHUNKS, MAX_NACK_INDEXES, Refusal, Subscribe, decode, encode, encode_ack, needs_ack};
use manifold_protocol::session::MAX_PAYLOAD;
use manifold_protocol::wire::Address;

fn round_trip(control: &Control) -> Option<Control> {
    match decode(&encode(7, control)) {
        Some(Decoded::Message(_, control)) => Some(control),
        _ => None,
    }
}

fn feeds_of(bytes: &[u8]) -> Vec<FeedInfo> {
    match decode(bytes) {
        Some(Decoded::Message(_, Control::FeedList(feeds))) => feeds,
        other => panic!("not a feed list: {other:?}"),
    }
}

fn names(feeds: &[FeedInfo]) -> Vec<&str> {
    feeds.iter().map(|feed| feed.name.as_str()).collect()
}

fn titled(name: &str, title: &str) -> FeedInfo {
    FeedInfo { title: title.to_string(), ..FeedInfo::new(name, 1, 1, 1, false) }
}

#[test]
fn every_message_survives_encoding() {
    for control in [Control::Ping, Control::PairConfirm, Control::PairReject, Control::Bye] {
        assert_eq!(round_trip(&control), Some(control));
    }
    let feeds = Control::FeedList(vec![FeedInfo::new("alpha", 720, 1080, 30, false), FeedInfo::new("cam é", 1920, 1080, 60, true)]);
    assert_eq!(round_trip(&feeds), Some(feeds));
    assert_eq!(round_trip(&Control::FeedList(vec![])), Some(Control::FeedList(vec![])));
}

#[test]
fn the_sound_only_flag_survives_encoding_and_a_no_size_feed_with_sound_is_not_taken_for_one() {
    let sound = FeedInfo { sound_only: true, ..FeedInfo::new("PC sound", 0, 0, 0, true) };
    let feeds = vec![sound, FeedInfo::new("no size", 0, 0, 0, true), FeedInfo::new("picture", 1280, 720, 30, true)];
    let decoded = feeds_of(&encode(1, &Control::FeedList(feeds.clone())));
    assert_eq!(decoded, feeds);
    assert_eq!(decoded.iter().map(|feed| feed.sound_only).collect::<Vec<_>>(), [true, false, false]);
}

#[test]
fn the_alpha_flag_survives_encoding_without_making_the_feed_look_like_it_has_sound() {
    let avatar = FeedInfo { has_alpha: true, ..FeedInfo::new("avatar", 720, 1080, 30, false) };
    let with_sound = FeedInfo { has_alpha: true, ..FeedInfo::new("radio", 720, 1080, 30, true) };
    let decoded = feeds_of(&encode(1, &Control::FeedList(vec![avatar.clone(), with_sound.clone()])));
    assert_eq!(decoded, [avatar, with_sound]);
    assert_eq!(decoded.iter().map(|feed| feed.has_audio).collect::<Vec<_>>(), [false, true]);
}

#[test]
fn an_alpha_request_keeps_its_rate_and_an_older_request_reads_as_opaque() {
    let alpha = Control::Subscribe(Subscribe { audio: true, fps: 30, alpha: true, ..Subscribe::new(1, "avatar", 720, 1080, 2_000) });
    let other = Control::Subscribe(Subscribe { audio: true, fps: 45, ..Subscribe::new(1, "avatar", 720, 1080, 2_000) });
    assert_eq!(round_trip(&alpha), Some(alpha));
    assert_eq!(round_trip(&other), Some(other));
    let Some(Control::Subscribe(plain)) = round_trip(&Control::Subscribe(Subscribe::new(1, "avatar", 720, 1080, 2_000))) else { panic!() };
    assert!(!plain.alpha);
}

#[test]
fn a_title_travels_beside_the_name_and_a_feed_without_one_is_encoded_as_before() {
    let with_title = FeedInfo { title: "Alpha: new tab".into(), ..FeedInfo::new("alpha", 720, 1080, 30, false) };
    let plain = FeedInfo::new("camera", 1280, 720, 30, true);
    let decoded = feeds_of(&encode(1, &Control::FeedList(vec![with_title.clone(), plain.clone()])));
    assert_eq!(decoded, [with_title, plain.clone()]);
    assert_eq!(decoded.iter().map(FeedInfo::label).collect::<Vec<_>>(), ["Alpha: new tab", "camera"]);
    let same_as_name = FeedInfo { title: "camera".into(), ..plain.clone() };
    assert_eq!(encode(1, &Control::FeedList(vec![plain])).len(), encode(1, &Control::FeedList(vec![same_as_name])).len());
}

#[test]
fn a_list_from_a_hub_that_has_no_titles_reads_with_the_names_as_labels() {
    let old = encode(1, &Control::FeedList(vec![FeedInfo::new("alpha", 720, 1080, 30, false)]));
    assert_eq!(feeds_of(&old)[0].label(), "alpha");
}

#[test]
fn a_damaged_tail_costs_the_titles_and_not_the_list() {
    let full = encode(1, &Control::FeedList(vec![titled("alpha", "Alpha: new tab"), titled("beta", "Beta")]));
    for cut in [1, 5, 14] {
        assert_eq!(names(&feeds_of(&full[..full.len() - cut])), ["alpha", "beta"], "cut {cut}");
    }
}

#[test]
fn a_title_with_control_characters_or_as_long_as_a_packet_is_left_out() {
    let sent = encode(1, &Control::FeedList(vec![titled("alpha", "bad\ntitle"), titled("beta", &"x".repeat(300)), titled("gamma", "fine")]));
    assert_eq!(feeds_of(&sent).iter().map(FeedInfo::label).collect::<Vec<_>>(), ["alpha", "beta", "fine"]);
}

#[test]
fn the_id_and_ack_are_carried() {
    assert_eq!(decode(&encode_ack(42)), Some(Decoded::Ack(42)));
    assert_eq!(decode(&encode(9, &Control::Bye)), Some(Decoded::Message(9, Control::Bye)));
}

#[test]
fn a_feed_list_never_overflows_a_packet() {
    let many: Vec<FeedInfo> = (0..200).map(|i| FeedInfo::new(&format!("feed number {i} with a long name"), 1, 1, 1, false)).collect();
    let bytes = encode(1, &Control::FeedList(many.clone()));
    assert!(bytes.len() <= MAX_PAYLOAD);
    let decoded = feeds_of(&bytes);
    assert!(!decoded.is_empty() && decoded.len() <= MAX_FEEDS);
    assert_eq!(decoded[0], many[0]);
}

#[test]
fn a_name_too_long_to_encode_is_left_out() {
    let too_long = FeedInfo::new(&"😀".repeat(64), 1, 1, 1, false);
    let decoded = feeds_of(&encode(1, &Control::FeedList(vec![too_long, FeedInfo::new("ok", 1, 1, 1, false)])));
    assert_eq!(names(&decoded), ["ok"]);
}

#[test]
fn feeds_with_unusable_names_from_the_other_side_are_dropped() {
    let sent = encode(1, &Control::FeedList(vec![FeedInfo::new("bad\nname", 1, 1, 1, false), FeedInfo::new("   ", 1, 1, 1, false), FeedInfo::new("good", 1, 1, 1, false)]));
    assert_eq!(names(&feeds_of(&sent)), ["good"]);
}

#[test]
fn feeds_with_an_absurd_size_from_the_other_side_are_dropped() {
    let sent = encode(1, &Control::FeedList(vec![FeedInfo::new("huge", 60_000, 1, 1, false), FeedInfo::new("fine", 1920, 1080, 30, false)]));
    assert_eq!(names(&feeds_of(&sent)), ["fine"]);
}

#[test]
fn junk_is_refused_without_panicking() {
    assert_eq!(decode(&[]), None);
    assert_eq!(decode(&[0; 4]), None);
    let truncated = encode(1, &Control::FeedList(vec![FeedInfo::new("alpha", 720, 1080, 30, false)]));
    for length in 5..truncated.len() {
        assert_eq!(decode(&truncated[..length]), Some(Decoded::Unrecognized(1)), "length {length}");
    }
    let mut liar = encode(1, &Control::FeedList(vec![]));
    liar[5] = 0x7F;
    liar[6] = 0x7F;
    assert_eq!(decode(&liar), Some(Decoded::Unrecognized(1)));
}

#[test]
fn a_kind_from_a_newer_version_is_recognized_as_unknown_and_keeps_its_id() {
    assert_eq!(decode(&[99, 0, 0, 0, 1]), Some(Decoded::Unrecognized(1)));
    assert_eq!(decode(&[40, 1, 2, 3, 4, 9, 9]), Some(Decoded::Unrecognized(0x01020304)));
}

#[test]
fn subscription_messages_survive_encoding() {
    let subscribe = Subscribe::new(65_535, "alpha", 720, 1080, 2_500);
    for control in [
        Control::Subscribe(subscribe.clone()),
        Control::Subscribe(Subscribe { audio: true, ..subscribe }),
        Control::Unsubscribe(3),
        Control::KeyframeRequest(65_000),
    ] {
        assert_eq!(round_trip(&control), Some(control));
    }
}

#[test]
fn a_refusal_carries_its_reason_and_an_unknown_reason_reads_as_failed() {
    for reason in [Refusal::NotShared, Refusal::NotFound, Refusal::Busy, Refusal::Failed] {
        let refused = Control::SubscribeRefused { stream_id: 9, reason };
        assert_eq!(round_trip(&refused), Some(refused));
    }
    assert_eq!(decode(&[14, 0, 0, 0, 5, 0, 9, 99]), Some(Decoded::Message(5, Control::SubscribeRefused { stream_id: 9, reason: Refusal::Failed })));
    assert!(needs_ack(&Control::SubscribeRefused { stream_id: 9, reason: Refusal::NotFound }));
}

#[test]
fn measurement_messages_survive_encoding_and_are_never_resent() {
    let request = Control::TimeRequest(1_234_567_890_123);
    let reply = Control::TimeReply(i64::MAX);
    let stats = Control::SenderStats { stream_id: 9, bitrate_kbps: 4_300, fps10: 598, encode_ms10: 87, send_ms10: 12 };
    for control in [request, reply, stats] {
        assert_eq!(round_trip(&control), Some(control.clone()));
        assert!(!needs_ack(&control), "{control:?}");
    }
    assert!(!needs_ack(&Control::Ping));
    assert!(needs_ack(&Control::Subscribe(Subscribe::new(1, "alpha", 1, 1, 1))));
}

#[test]
fn the_bytes_of_the_measurement_messages_are_the_ones_the_android_hub_writes() {
    assert_eq!(encode(1, &Control::TimeRequest(0x0102030405060708)), [9, 0, 0, 0, 1, 1, 2, 3, 4, 5, 6, 7, 8]);
    assert_eq!(
        encode(2, &Control::SenderStats { stream_id: 3, bitrate_kbps: 2_000, fps10: 300, encode_ms10: 80, send_ms10: 5 }),
        [11, 0, 0, 0, 2, 0, 3, 0x07, 0xD0, 0x01, 0x2C, 0, 80, 0, 5]
    );
}

#[test]
fn a_request_to_send_fragments_again_survives_encoding_and_is_never_resent() {
    let some = Control::Nack { stream_id: 7, frame_id: -5, indexes: vec![0, 3, 4_095] };
    let whole = Control::Nack { stream_id: 7, frame_id: 1_000_000, indexes: vec![] };
    assert_eq!(round_trip(&some), Some(some.clone()));
    assert_eq!(round_trip(&whole), Some(whole));
    assert!(!needs_ack(&some));
}

#[test]
fn a_request_for_lost_sound_names_the_chunks_it_misses() {
    let some = Control::AudioNack { stream_id: 9, timestamps: vec![90_000, -1_920] };
    assert_eq!(round_trip(&some), Some(some.clone()));
    assert!(!needs_ack(&some));

    let mut bytes = encode(1, &Control::AudioNack { stream_id: 9, timestamps: vec![5; MAX_NACK_CHUNKS] });
    bytes.extend_from_slice(&[0, 0, 0, 5]);
    assert_eq!(decode(&bytes), Some(Decoded::Unrecognized(1)), "more than anyone would ask for");
    bytes.truncate(8);
    assert_eq!(decode(&bytes), Some(Decoded::Unrecognized(1)), "cut short");
}

#[test]
fn a_request_for_more_pieces_than_fit_becomes_a_request_for_the_whole_frame() {
    let huge = Control::Nack { stream_id: 1, frame_id: 2, indexes: (0..=MAX_NACK_INDEXES as u16).collect() };
    assert_eq!(round_trip(&huge), Some(Control::Nack { stream_id: 1, frame_id: 2, indexes: vec![] }));
    let most = encode(1, &Control::Nack { stream_id: 1, frame_id: 2, indexes: (0..MAX_NACK_INDEXES as u16).collect() });
    assert!(most.len() <= MAX_PAYLOAD);
}

#[test]
fn a_request_that_claims_too_many_pieces_is_not_decoded() {
    let mut bytes = encode(1, &Control::Nack { stream_id: 1, frame_id: 2, indexes: vec![5] });
    bytes[11] = 0x7F;
    bytes[12] = 0x7F;
    assert_eq!(decode(&bytes), Some(Decoded::Unrecognized(1)));
}

#[test]
fn the_bytes_of_a_request_to_send_again_are_the_ones_the_android_hub_writes() {
    assert_eq!(
        encode(3, &Control::Nack { stream_id: 7, frame_id: 256, indexes: vec![1, 9] }),
        [12, 0, 0, 0, 3, 0, 7, 0, 0, 0x01, 0x00, 0, 2, 0, 1, 0, 9]
    );
}

#[test]
fn a_report_on_a_stream_survives_encoding_and_is_never_resent() {
    let report = Control::StreamReport { stream_id: 5, window_ms: 500, fragments: 420, resend_requests: 6, lost_frames: 1, jitter_ms10: 38 };
    assert_eq!(round_trip(&report), Some(report.clone()));
    assert!(!needs_ack(&report));
    assert_eq!(encode(4, &report), [13, 0, 0, 0, 4, 0, 5, 0x01, 0xF4, 0x01, 0xA4, 0, 6, 0, 1, 0, 38]);
}

#[test]
fn a_subscribe_request_nobody_should_make_is_not_decoded() {
    for request in [
        Subscribe::new(1, "bad\nname", 720, 1080, 2_000),
        Subscribe::new(1, "   ", 720, 1080, 2_000),
        Subscribe::new(1, "alpha", 0, 1080, 2_000),
        Subscribe::new(1, "alpha", 720, 0, 2_000),
        Subscribe::new(1, "alpha", 60_000, 1080, 2_000),
        Subscribe::new(1, "alpha", 720, 1080, 0),
    ] {
        assert_eq!(decode(&encode(1, &Control::Subscribe(request.clone()))), Some(Decoded::Unrecognized(1)), "{request:?}");
    }
}

#[test]
fn the_frame_rate_travels_with_a_subscribe_and_is_left_out_when_it_is_the_default() {
    let sixty = Control::Subscribe(Subscribe { audio: true, fps: 60, ..Subscribe::new(1, "alpha", 720, 1080, 2_000) });
    let plain = Control::Subscribe(Subscribe { audio: true, ..Subscribe::new(1, "alpha", 720, 1080, 2_000) });
    assert_eq!(round_trip(&sixty), Some(sixty.clone()));
    assert_eq!(round_trip(&plain), Some(plain.clone()));
    assert_eq!(encode(1, &plain).len() + 1, encode(1, &sixty).len(), "the default adds no byte, so older hubs read the same message");
}

#[test]
fn a_frame_rate_out_of_range_is_brought_back_into_it() {
    let bytes = encode(1, &Control::Subscribe(Subscribe { fps: 60, ..Subscribe::new(1, "alpha", 720, 1080, 2_000) }));
    let fps_with_last = |last: u8| {
        let mut changed = bytes.clone();
        *changed.last_mut().unwrap() = last;
        match decode(&changed) {
            Some(Decoded::Message(_, Control::Subscribe(request))) => request.fps,
            other => panic!("not a subscribe: {other:?}"),
        }
    };
    assert_eq!(fps_with_last(200), 60);
    assert_eq!(fps_with_last(0), 1);
}

#[test]
fn a_subscribe_without_the_audio_byte_means_no_audio() {
    let with_flag = encode(1, &Control::Subscribe(Subscribe { audio: true, ..Subscribe::new(1, "alpha", 720, 1080, 2_000) }));
    assert_eq!(decode(&with_flag[..with_flag.len() - 1]), Some(Decoded::Message(1, Control::Subscribe(Subscribe::new(1, "alpha", 720, 1080, 2_000)))));
}

#[test]
fn a_truncated_subscribe_is_refused_without_panicking() {
    let full = encode(1, &Control::Subscribe(Subscribe::new(1, "alpha", 720, 1080, 2_000)));
    // The audio byte is optional, so a request cut right after the name is still a request.
    for length in 5..full.len() - 1 {
        assert_eq!(decode(&full[..length]), Some(Decoded::Unrecognized(1)), "length {length}");
    }
}

#[test]
fn addresses_survive_encoding_and_only_reachable_ones_are_kept() {
    let tailscale = Address::new("100.77.195.122", 47200);
    let lan = Address::new("192.168.0.100", 47200);
    let sent = Control::Addresses(vec![tailscale.clone(), lan.clone(), Address::new("phone.local", 47200)]);
    assert_eq!(round_trip(&sent), Some(Control::Addresses(vec![tailscale, lan.clone()])));
    let mut unusable: Vec<Address> = ["127.0.0.1", "0.0.0.0", "224.0.0.1", "255.255.255.255", "169.254.3.4"].iter().map(|host| Address::new(*host, 47200)).collect();
    unusable.push(Address::new("10.0.0.2", 0));
    unusable.push(lan.clone());
    assert_eq!(round_trip(&Control::Addresses(unusable)), Some(Control::Addresses(vec![lan])));
}

#[test]
fn more_addresses_than_allowed_are_not_read_as_a_list() {
    let mut bytes = vec![15, 0, 0, 0, 9, MAX_ADDRESSES as u8 + 1];
    bytes.extend(std::iter::repeat_n(10, 6 * (MAX_ADDRESSES + 1)));
    assert_eq!(decode(&bytes), Some(Decoded::Unrecognized(9)));
}

#[test]
fn only_plain_dotted_addresses_are_sent() {
    let plain = Address::new("10.0.0.2", 47200);
    let mut sent: Vec<Address> = ["+10.0.0.2", "10.0.0.256", "10.0.0", "1.2.3.4.5", "0x10.0.0.1"].iter().map(|host| Address::new(*host, 47200)).collect();
    sent.push(plain.clone());
    assert_eq!(round_trip(&Control::Addresses(sent)), Some(Control::Addresses(vec![plain])));
}
