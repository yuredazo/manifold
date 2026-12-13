use manifold_protocol::control::{Control, FeedInfo, Input, MouseButton, PadState, Refusal, Subscribe};
use manifold_protocol::crypto::{from_hex, to_hex};
use manifold_protocol::devices::Device;
use manifold_protocol::endpoint::Event;
use manifold_protocol::wire::Address;
use serde_json::{Value, json};

pub type Parsed<T> = Result<T, String>;

pub fn field<'a>(value: &'a Value, name: &str) -> Parsed<&'a Value> {
    value.get(name).ok_or_else(|| format!("missing {name}"))
}

pub fn text(value: &Value, name: &str) -> Parsed<String> {
    field(value, name)?.as_str().map(str::to_string).ok_or_else(|| format!("{name} is not text"))
}

pub fn flag(value: &Value, name: &str) -> Parsed<bool> {
    field(value, name)?.as_bool().ok_or_else(|| format!("{name} is not true or false"))
}

pub fn number(value: &Value, name: &str) -> Parsed<i64> {
    field(value, name)?.as_i64().ok_or_else(|| format!("{name} is not a whole number"))
}

// The Android hub counts in Int and Long, so values outside a field's range are capped, as its own encoder did.
fn ranged<T: TryFrom<i64> + Copy>(value: &Value, name: &str, low: T, high: T) -> Parsed<T>
where
    i64: From<T>,
{
    let raw = number(value, name)?;
    Ok(T::try_from(raw.clamp(i64::from(low), i64::from(high))).unwrap_or(low))
}

fn u16_of(value: &Value, name: &str) -> Parsed<u16> {
    ranged(value, name, u16::MIN, u16::MAX)
}

fn i16_of(value: &Value, name: &str) -> Parsed<i16> {
    ranged(value, name, i16::MIN, i16::MAX)
}

fn u8_of(value: &Value, name: &str) -> Parsed<u8> {
    ranged(value, name, u8::MIN, u8::MAX)
}

// seq values are Kotlin Ints that wrap the same way, so the bits are kept rather than capped.
fn seq_of(value: &Value, name: &str) -> Parsed<u32> {
    Ok(number(value, name)? as u32)
}

fn i32_of(value: &Value, name: &str) -> Parsed<i32> {
    ranged(value, name, i32::MIN, i32::MAX)
}

pub fn address(text: &str) -> Parsed<Address> {
    Address::parse(text, 0).ok_or_else(|| format!("'{text}' is not an address"))
}

fn addresses(value: &Value) -> Parsed<Vec<Address>> {
    value.as_array().ok_or("addresses is not a list")?.iter().map(|item| address(item.as_str().unwrap_or_default())).collect()
}

pub fn device(device: &Device) -> Value {
    json!({
        "publicKey": device.public_key,
        "name": device.name,
        "address": device.address,
        "others": device.others,
        "receive": device.receive,
        "send": device.send,
    })
}

pub fn device_from(value: &Value) -> Parsed<Device> {
    let address = field(value, "address")?.as_str().map(str::to_string);
    let others = field(value, "others")?.as_array().ok_or("others is not a list")?.iter().filter_map(|item| item.as_str().map(str::to_string)).collect();
    Ok(Device { address, others, receive: flag(value, "receive")?, send: flag(value, "send")?, ..Device::new(&text(value, "publicKey")?, &text(value, "name")?, None) })
}

fn feed(feed: &FeedInfo) -> Value {
    json!({
        "name": feed.name,
        "width": feed.width,
        "height": feed.height,
        "fps": feed.fps,
        "hasAudio": feed.has_audio,
        "soundOnly": feed.sound_only,
        "hasAlpha": feed.has_alpha,
        "title": feed.title,
        "controllable": feed.controllable,
        "clipboard": feed.clipboard,
    })
}

fn feed_from(value: &Value) -> Parsed<FeedInfo> {
    Ok(FeedInfo {
        name: text(value, "name")?,
        width: u16_of(value, "width")?,
        height: u16_of(value, "height")?,
        fps: u8_of(value, "fps")?,
        has_audio: flag(value, "hasAudio")?,
        sound_only: flag(value, "soundOnly")?,
        has_alpha: flag(value, "hasAlpha")?,
        title: text(value, "title")?,
        controllable: flag(value, "controllable")?,
        clipboard: flag(value, "clipboard")?,
    })
}

fn subscribe(request: &Subscribe) -> Value {
    json!({
        "streamId": request.stream_id,
        "feed": request.feed,
        "width": request.width,
        "height": request.height,
        "bitrateKbps": request.bitrate_kbps,
        "audio": request.audio,
        "fps": request.fps,
        "alpha": request.alpha,
    })
}

fn subscribe_from(value: &Value) -> Parsed<Subscribe> {
    Ok(Subscribe {
        stream_id: u16_of(value, "streamId")?,
        feed: text(value, "feed")?,
        width: u16_of(value, "width")?,
        height: u16_of(value, "height")?,
        bitrate_kbps: u16_of(value, "bitrateKbps")?,
        audio: flag(value, "audio")?,
        fps: u8_of(value, "fps")?,
        alpha: flag(value, "alpha")?,
    })
}

fn refusal_name(reason: Refusal) -> &'static str {
    match reason {
        Refusal::NotShared => "notShared",
        Refusal::NotFound => "notFound",
        Refusal::Busy => "busy",
        Refusal::Failed => "failed",
    }
}

fn refusal_from(name: &str) -> Refusal {
    match name {
        "notShared" => Refusal::NotShared,
        "notFound" => Refusal::NotFound,
        "busy" => Refusal::Busy,
        _ => Refusal::Failed,
    }
}

fn button_from(code: i64) -> Parsed<MouseButton> {
    MouseButton::ALL.into_iter().find(|button| *button as i64 == code).ok_or_else(|| format!("no mouse button {code}"))
}

fn input(input: &Input) -> Value {
    match input {
        Input::Pointer { stream_id, seq, x, y } => json!({ "type": "pointer", "streamId": stream_id, "seq": seq, "x": x, "y": y }),
        Input::Motion { stream_id, dx, dy } => json!({ "type": "motion", "streamId": stream_id, "dx": dx, "dy": dy }),
        Input::Button { stream_id, seq, button, down, at } => {
            json!({ "type": "button", "streamId": stream_id, "seq": seq, "button": *button as u8, "down": down, "x": at.map(|at| at.0), "y": at.map(|at| at.1) })
        }
        Input::Scroll { stream_id, dx, dy } => json!({ "type": "scroll", "streamId": stream_id, "dx": dx, "dy": dy }),
        Input::Key { stream_id, seq, usage, down } => json!({ "type": "key", "streamId": stream_id, "seq": seq, "usage": usage, "down": down }),
        Input::Text { stream_id, seq, text } => json!({ "type": "text", "streamId": stream_id, "seq": seq, "text": text }),
        Input::Release { stream_id, seq, key_seq } => json!({ "type": "release", "streamId": stream_id, "seq": seq, "keySeq": key_seq }),
        Input::Gamepad { stream_id, seq, pad, state } => json!({
            "type": "gamepad", "streamId": stream_id, "seq": seq, "pad": pad, "buttons": state.buttons,
            "leftTrigger": state.left_trigger, "rightTrigger": state.right_trigger,
            "leftX": state.left_x, "leftY": state.left_y, "rightX": state.right_x, "rightY": state.right_y,
        }),
    }
}

fn input_from(value: &Value) -> Parsed<Input> {
    let stream_id = u16_of(value, "streamId")?;
    Ok(match text(value, "type")?.as_str() {
        "pointer" => Input::Pointer { stream_id, seq: seq_of(value, "seq")?, x: u16_of(value, "x")?, y: u16_of(value, "y")? },
        "motion" => Input::Motion { stream_id, dx: i16_of(value, "dx")?, dy: i16_of(value, "dy")? },
        "button" => {
            let at = match (value.get("x").and_then(Value::as_i64), value.get("y").and_then(Value::as_i64)) {
                (Some(_), Some(_)) => Some((u16_of(value, "x")?, u16_of(value, "y")?)),
                _ => None,
            };
            Input::Button { stream_id, seq: seq_of(value, "seq")?, button: button_from(number(value, "button")?)?, down: flag(value, "down")?, at }
        }
        "scroll" => Input::Scroll { stream_id, dx: i16_of(value, "dx")?, dy: i16_of(value, "dy")? },
        "key" => Input::Key { stream_id, seq: seq_of(value, "seq")?, usage: u16_of(value, "usage")?, down: flag(value, "down")? },
        "text" => Input::Text { stream_id, seq: seq_of(value, "seq")?, text: text(value, "text")? },
        "release" => Input::Release { stream_id, seq: seq_of(value, "seq")?, key_seq: seq_of(value, "keySeq")? },
        "gamepad" => Input::Gamepad {
            stream_id,
            seq: seq_of(value, "seq")?,
            pad: u8_of(value, "pad")?,
            state: PadState {
                buttons: u16_of(value, "buttons")?,
                left_trigger: u8_of(value, "leftTrigger")?,
                right_trigger: u8_of(value, "rightTrigger")?,
                left_x: i16_of(value, "leftX")?,
                left_y: i16_of(value, "leftY")?,
                right_x: i16_of(value, "rightX")?,
                right_y: i16_of(value, "rightY")?,
            },
        },
        other => return Err(format!("no input called {other}")),
    })
}

pub fn control(control: &Control) -> Value {
    match control {
        Control::Ping => json!({ "type": "ping" }),
        Control::PairConfirm => json!({ "type": "pairConfirm" }),
        Control::PairReject => json!({ "type": "pairReject" }),
        Control::Bye => json!({ "type": "bye" }),
        Control::FeedList(feeds) => json!({ "type": "feedList", "feeds": feeds.iter().map(feed).collect::<Vec<_>>() }),
        Control::Subscribe(request) => json!({ "type": "subscribe", "request": subscribe(request) }),
        Control::SubscribeRefused { stream_id, reason } => json!({ "type": "subscribeRefused", "streamId": stream_id, "reason": refusal_name(*reason) }),
        Control::Unsubscribe(stream_id) => json!({ "type": "unsubscribe", "streamId": stream_id }),
        Control::KeyframeRequest(stream_id) => json!({ "type": "keyframeRequest", "streamId": stream_id }),
        Control::TimeRequest(sent_at) => json!({ "type": "timeRequest", "sentAt": sent_at }),
        Control::TimeReply(sent_at) => json!({ "type": "timeReply", "sentAt": sent_at }),
        Control::Nack { stream_id, frame_id, indexes } => json!({ "type": "nack", "streamId": stream_id, "frameId": frame_id, "indexes": indexes }),
        Control::StreamReport { stream_id, window_ms, fragments, resend_requests, lost_frames, jitter_ms10 } => json!({
            "type": "streamReport", "streamId": stream_id, "windowMs": window_ms, "fragments": fragments,
            "resendRequests": resend_requests, "lostFrames": lost_frames, "jitterMs10": jitter_ms10,
        }),
        Control::SenderStats { stream_id, bitrate_kbps, fps10, encode_ms10, send_ms10 } => json!({
            "type": "senderStats", "streamId": stream_id, "bitrateKbps": bitrate_kbps, "fps10": fps10, "encodeMs10": encode_ms10, "sendMs10": send_ms10,
        }),
        Control::Addresses(list) => json!({ "type": "addresses", "addresses": list.iter().map(Address::to_string).collect::<Vec<_>>() }),
        Control::Input(event) => json!({ "type": "input", "input": input(event) }),
        Control::PointerCaptured { stream_id, captured } => json!({ "type": "pointerCaptured", "streamId": stream_id, "captured": captured }),
        Control::Rumble { stream_id, pad, large, small } => json!({ "type": "rumble", "streamId": stream_id, "pad": pad, "large": large, "small": small }),
        Control::Clipboard { stream_id, seq, part, count, data } => {
            json!({ "type": "clipboard", "streamId": stream_id, "seq": seq, "part": part, "count": count, "data": to_hex(data) })
        }
    }
}

pub fn control_from(value: &Value) -> Parsed<Control> {
    Ok(match text(value, "type")?.as_str() {
        "ping" => Control::Ping,
        "pairConfirm" => Control::PairConfirm,
        "pairReject" => Control::PairReject,
        "bye" => Control::Bye,
        "feedList" => Control::FeedList(field(value, "feeds")?.as_array().ok_or("feeds is not a list")?.iter().map(feed_from).collect::<Parsed<_>>()?),
        "subscribe" => Control::Subscribe(subscribe_from(field(value, "request")?)?),
        "subscribeRefused" => Control::SubscribeRefused { stream_id: u16_of(value, "streamId")?, reason: refusal_from(&text(value, "reason")?) },
        "unsubscribe" => Control::Unsubscribe(u16_of(value, "streamId")?),
        "keyframeRequest" => Control::KeyframeRequest(u16_of(value, "streamId")?),
        "timeRequest" => Control::TimeRequest(number(value, "sentAt")?),
        "timeReply" => Control::TimeReply(number(value, "sentAt")?),
        "nack" => Control::Nack {
            stream_id: u16_of(value, "streamId")?,
            frame_id: i32_of(value, "frameId")?,
            indexes: field(value, "indexes")?.as_array().ok_or("indexes is not a list")?.iter().map(|index| index.as_u64().map(|it| it.min(u16::MAX as u64) as u16).ok_or("an index is not a number")).collect::<Result<_, _>>()?,
        },
        "streamReport" => Control::StreamReport {
            stream_id: u16_of(value, "streamId")?,
            window_ms: u16_of(value, "windowMs")?,
            fragments: u16_of(value, "fragments")?,
            resend_requests: u16_of(value, "resendRequests")?,
            lost_frames: u16_of(value, "lostFrames")?,
            jitter_ms10: u16_of(value, "jitterMs10")?,
        },
        "senderStats" => Control::SenderStats {
            stream_id: u16_of(value, "streamId")?,
            bitrate_kbps: u16_of(value, "bitrateKbps")?,
            fps10: u16_of(value, "fps10")?,
            encode_ms10: u16_of(value, "encodeMs10")?,
            send_ms10: u16_of(value, "sendMs10")?,
        },
        "addresses" => Control::Addresses(addresses(field(value, "addresses")?)?),
        "input" => Control::Input(input_from(field(value, "input")?)?),
        "pointerCaptured" => Control::PointerCaptured { stream_id: u16_of(value, "streamId")?, captured: flag(value, "captured")? },
        "rumble" => Control::Rumble { stream_id: u16_of(value, "streamId")?, pad: u8_of(value, "pad")?, large: u8_of(value, "large")?, small: u8_of(value, "small")? },
        "clipboard" => Control::Clipboard {
            stream_id: u16_of(value, "streamId")?,
            seq: seq_of(value, "seq")?,
            part: u16_of(value, "part")?,
            count: u16_of(value, "count")?,
            data: from_hex(&text(value, "data")?).ok_or("data is not hex")?,
        },
        other => return Err(format!("no control called {other}")),
    })
}

// Video and audio are left out: they travel as bytes beside the JSON.
pub fn event(event: &Event) -> Option<Value> {
    Some(match event {
        Event::PairingCode { address, remote_name, code } => json!({ "event": "pairingCode", "address": address.to_string(), "remoteName": remote_name, "code": code }),
        Event::Paired(d) => json!({ "event": "paired", "device": device(d) }),
        Event::PairingFailed(reason) => json!({ "event": "pairingFailed", "reason": reason }),
        Event::LinkUp(d, at) => json!({ "event": "linkUp", "device": device(d), "address": at.to_string() }),
        Event::LinkDown(d) => json!({ "event": "linkDown", "device": device(d) }),
        Event::LinkResumed(d) => json!({ "event": "linkResumed", "device": device(d) }),
        Event::ConnectFailed(d) => json!({ "event": "connectFailed", "device": device(d) }),
        Event::Feeds(d, feeds) => json!({ "event": "control", "device": device(d), "control": control(&Control::FeedList(feeds.clone())) }),
        Event::Addresses(d, list) => json!({ "event": "control", "device": device(d), "control": control(&Control::Addresses(list.clone())) }),
        Event::Subscribe(d, request) => json!({ "event": "control", "device": device(d), "control": control(&Control::Subscribe(request.clone())) }),
        Event::SubscribeRefused { device: d, stream_id, reason } => {
            json!({ "event": "control", "device": device(d), "control": control(&Control::SubscribeRefused { stream_id: *stream_id, reason: *reason }) })
        }
        Event::Unsubscribe(d, stream_id) => json!({ "event": "control", "device": device(d), "control": control(&Control::Unsubscribe(*stream_id)) }),
        Event::KeyframeRequest(d, stream_id) => json!({ "event": "control", "device": device(d), "control": control(&Control::KeyframeRequest(*stream_id)) }),
        Event::Input(d, event) => json!({ "event": "control", "device": device(d), "control": control(&Control::Input(event.clone())) }),
        Event::PointerCaptured(d, stream_id, captured) => {
            json!({ "event": "control", "device": device(d), "control": control(&Control::PointerCaptured { stream_id: *stream_id, captured: *captured }) })
        }
        Event::Rumble { device: d, stream_id, pad, large, small } => json!({
            "event": "control", "device": device(d),
            "control": control(&Control::Rumble { stream_id: *stream_id, pad: *pad, large: *large, small: *small }),
        }),
        Event::Clipboard { device: d, stream_id, seq, part, count, data } => json!({
            "event": "control", "device": device(d),
            "control": control(&Control::Clipboard { stream_id: *stream_id, seq: *seq, part: *part, count: *count, data: data.clone() }),
        }),
        Event::Nack { device: d, stream_id, frame_id, indexes } => json!({
            "event": "control", "device": device(d),
            "control": control(&Control::Nack { stream_id: *stream_id, frame_id: *frame_id, indexes: indexes.clone() }),
        }),
        Event::StreamReport { device: d, stream_id, window_ms, fragments, resend_requests, lost_frames, jitter_ms10 } => json!({
            "event": "control", "device": device(d),
            "control": control(&Control::StreamReport {
                stream_id: *stream_id, window_ms: *window_ms, fragments: *fragments,
                resend_requests: *resend_requests, lost_frames: *lost_frames, jitter_ms10: *jitter_ms10,
            }),
        }),
        Event::SenderStats { device: d, stream_id, bitrate_kbps, fps10, encode_ms10, send_ms10 } => json!({
            "event": "control", "device": device(d),
            "control": control(&Control::SenderStats { stream_id: *stream_id, bitrate_kbps: *bitrate_kbps, fps10: *fps10, encode_ms10: *encode_ms10, send_ms10: *send_ms10 }),
        }),
        Event::Log(line) => json!({ "event": "log", "text": line }),
        Event::Video(..) | Event::Audio(..) => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round_trip(original: Control) {
        assert_eq!(control_from(&control(&original)), Ok(original));
    }

    #[test]
    fn every_control_comes_back_from_its_json() {
        let feed = FeedInfo { sound_only: true, has_alpha: true, title: "Tab".into(), controllable: true, clipboard: true, ..FeedInfo::new("alpha", 1280, 720, 60, true) };
        let state = PadState { buttons: 0x1234, left_trigger: 1, right_trigger: 255, left_x: -32768, left_y: 32767, right_x: 5, right_y: -5 };
        for original in [
            Control::Ping,
            Control::PairConfirm,
            Control::PairReject,
            Control::Bye,
            Control::FeedList(vec![feed, FeedInfo::new("b", 0, 0, 0, false)]),
            Control::Subscribe(Subscribe { audio: true, fps: 45, alpha: true, ..Subscribe::new(65_535, "alpha", 720, 1080, 2_000) }),
            Control::SubscribeRefused { stream_id: 9, reason: Refusal::NotShared },
            Control::SubscribeRefused { stream_id: 9, reason: Refusal::Busy },
            Control::Unsubscribe(3),
            Control::KeyframeRequest(4),
            Control::TimeRequest(i64::MIN),
            Control::TimeReply(i64::MAX),
            Control::Nack { stream_id: 1, frame_id: -5, indexes: vec![0, 4_095] },
            Control::StreamReport { stream_id: 5, window_ms: 500, fragments: 420, resend_requests: 6, lost_frames: 1, jitter_ms10: 38 },
            Control::SenderStats { stream_id: 9, bitrate_kbps: 4_300, fps10: 598, encode_ms10: 87, send_ms10: 12 },
            Control::Addresses(vec![Address::new("10.0.0.2", 47200)]),
            Control::Input(Input::Pointer { stream_id: 1, seq: u32::MAX, x: 65_535, y: 0 }),
            Control::Input(Input::Motion { stream_id: 1, dx: -3, dy: 4 }),
            Control::Input(Input::Button { stream_id: 1, seq: 2, button: MouseButton::Forward, down: true, at: Some((1, 2)) }),
            Control::Input(Input::Button { stream_id: 1, seq: 3, button: MouseButton::Left, down: false, at: None }),
            Control::Input(Input::Scroll { stream_id: 1, dx: 0, dy: -120 }),
            Control::Input(Input::Key { stream_id: 1, seq: 4, usage: 0xE1, down: true }),
            Control::Input(Input::Text { stream_id: 1, seq: 5, text: "Grüße".into() }),
            Control::Input(Input::Release { stream_id: 1, seq: 6, key_seq: 7 }),
            Control::Input(Input::Gamepad { stream_id: 1, seq: 8, pad: 2, state }),
            Control::PointerCaptured { stream_id: 1, captured: true },
            Control::Rumble { stream_id: 1, pad: 0, large: 255, small: 3 },
            Control::Clipboard { stream_id: 1, seq: 9, part: 0, count: 2, data: vec![0, 1, 254, 255] },
        ] {
            round_trip(original);
        }
    }

    #[test]
    fn numbers_too_big_for_their_field_are_capped_as_before() {
        let stats = json!({ "type": "senderStats", "streamId": 1, "bitrateKbps": 900_000, "fps10": -5, "encodeMs10": 70_000, "sendMs10": 0 });
        assert_eq!(control_from(&stats), Ok(Control::SenderStats { stream_id: 1, bitrate_kbps: 65_535, fps10: 0, encode_ms10: 65_535, send_ms10: 0 }));
        let report = json!({ "type": "streamReport", "streamId": 5, "windowMs": 900_000, "fragments": 900_000, "resendRequests": 900_000, "lostFrames": 900_000, "jitterMs10": 900_000 });
        assert_eq!(control_from(&report), Ok(Control::StreamReport { stream_id: 5, window_ms: 65_535, fragments: 65_535, resend_requests: 65_535, lost_frames: 65_535, jitter_ms10: 65_535 }));
    }

    #[test]
    fn a_seq_keeps_its_bits_when_the_kotlin_int_wrapped() {
        let pointer = json!({ "type": "input", "input": { "type": "pointer", "streamId": 1, "seq": -1, "x": 0, "y": 0 } });
        assert_eq!(control_from(&pointer), Ok(Control::Input(Input::Pointer { stream_id: 1, seq: u32::MAX, x: 0, y: 0 })));
    }

    #[test]
    fn a_device_keeps_what_android_knows_of_it() {
        let original = Device { receive: true, others: vec!["10.0.0.3:47200".into()], ..Device::new(&"ab".repeat(32), "Desk", Some("10.0.0.2:47200")) };
        assert_eq!(device_from(&device(&original)), Ok(original));
    }

    #[test]
    fn broken_json_is_refused_with_a_reason() {
        assert!(control_from(&json!({ "type": "warp" })).is_err());
        assert!(control_from(&json!({ "type": "unsubscribe" })).is_err());
        assert!(control_from(&json!({ "type": "clipboard", "streamId": 1, "seq": 1, "part": 0, "count": 1, "data": "zz" })).is_err());
    }
}
