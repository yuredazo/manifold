use manifold_protocol::control::{Control, FeedInfo, Input, MouseButton, PadState, Refusal, Subscribe};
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

// The Android hub counts in Int and Long, so values outside a field's range are capped.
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

pub fn address(text: &str) -> Parsed<Address> {
    Address::parse(text, 0).ok_or_else(|| format!("'{text}' is not an address"))
}

pub fn addresses(value: &Value) -> Parsed<Vec<Address>> {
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

// Only what the Android hub sends; the core makes every other message itself.
pub fn control_from(value: &Value) -> Parsed<Control> {
    Ok(match text(value, "type")?.as_str() {
        "feedList" => Control::FeedList(field(value, "feeds")?.as_array().ok_or("feeds is not a list")?.iter().map(feed_from).collect::<Parsed<_>>()?),
        "subscribe" => Control::Subscribe(subscribe_from(field(value, "request")?)?),
        "subscribeRefused" => Control::SubscribeRefused { stream_id: u16_of(value, "streamId")?, reason: refusal_from(&text(value, "reason")?) },
        "unsubscribe" => Control::Unsubscribe(u16_of(value, "streamId")?),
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
        "input" => Control::Input(input_from(field(value, "input")?)?),
        other => return Err(format!("no control called {other}")),
    })
}

// Only what the Android hub acts on. Video, audio, resend requests and clipboard parts are handled before this.
pub fn event(event: &Event) -> Option<Value> {
    Some(match event {
        Event::PairingCode { address, remote_name, code } => json!({ "event": "pairingCode", "address": address.to_string(), "remoteName": remote_name, "code": code }),
        Event::Paired(d) => json!({ "event": "paired", "device": device(d) }),
        Event::PairingFailed(reason) => json!({ "event": "pairingFailed", "reason": reason }),
        Event::LinkUp(d, _) => json!({ "event": "linkUp", "device": device(d) }),
        Event::LinkDown(d) => json!({ "event": "linkDown", "device": device(d) }),
        Event::Feeds(d, feeds) => json!({ "event": "feeds", "device": device(d), "feeds": feeds.iter().map(feed).collect::<Vec<_>>() }),
        Event::Subscribe(d, request) => json!({ "event": "subscribe", "device": device(d), "request": subscribe(request) }),
        Event::SubscribeRefused { device: d, stream_id, reason } => {
            json!({ "event": "subscribeRefused", "device": device(d), "streamId": stream_id, "reason": refusal_name(*reason) })
        }
        Event::Unsubscribe(d, stream_id) => json!({ "event": "unsubscribe", "device": device(d), "streamId": stream_id }),
        Event::KeyframeRequest(d, stream_id) => json!({ "event": "keyframeRequest", "device": device(d), "streamId": stream_id }),
        Event::PointerCaptured(d, stream_id, captured) => json!({ "event": "pointerCaptured", "device": device(d), "streamId": stream_id, "captured": captured }),
        Event::Rumble { device: d, stream_id, pad, large, small } => {
            json!({ "event": "rumble", "device": device(d), "streamId": stream_id, "pad": pad, "large": large, "small": small })
        }
        Event::StreamReport { device: d, stream_id, window_ms, fragments, resend_requests, lost_frames, jitter_ms10 } => json!({
            "event": "streamReport", "device": device(d), "streamId": stream_id, "windowMs": window_ms, "fragments": fragments,
            "resendRequests": resend_requests, "lostFrames": lost_frames, "jitterMs10": jitter_ms10,
        }),
        Event::SenderStats { device: d, stream_id, bitrate_kbps, fps10, encode_ms10, send_ms10 } => json!({
            "event": "senderStats", "device": device(d), "streamId": stream_id, "bitrateKbps": bitrate_kbps, "fps10": fps10,
            "encodeMs10": encode_ms10, "sendMs10": send_ms10,
        }),
        Event::Log(line) => json!({ "event": "log", "text": line }),
        Event::LinkResumed(_) | Event::Input(..) | Event::Clipboard { .. } | Event::Nack { .. } | Event::Video(..) | Event::Audio(..) => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Parsed<Control> {
        control_from(&serde_json::from_str(text).unwrap())
    }

    #[test]
    fn a_feed_list_and_a_request_come_back_from_their_json() {
        let feed = FeedInfo { sound_only: true, has_alpha: true, title: "Tab".into(), controllable: true, clipboard: true, ..FeedInfo::new("alpha", 1280, 720, 60, true) };
        let list = json!({ "type": "feedList", "feeds": [super::feed(&feed)] });
        assert_eq!(control_from(&list), Ok(Control::FeedList(vec![feed])));
        let request = Subscribe { audio: true, fps: 45, alpha: true, ..Subscribe::new(65_535, "alpha", 720, 1080, 2_000) };
        let sent = json!({ "type": "subscribe", "request": subscribe(&request) });
        assert_eq!(control_from(&sent), Ok(Control::Subscribe(request)));
    }

    #[test]
    fn every_kind_of_input_is_read() {
        let state = PadState { buttons: 0x1234, left_trigger: 1, right_trigger: 255, left_x: -32768, left_y: 32767, right_x: 5, right_y: -5 };
        for (sent, expected) in [
            (r#"{"type":"pointer","streamId":1,"seq":7,"x":65535,"y":0}"#, Input::Pointer { stream_id: 1, seq: 7, x: 65_535, y: 0 }),
            (r#"{"type":"motion","streamId":1,"dx":-3,"dy":4}"#, Input::Motion { stream_id: 1, dx: -3, dy: 4 }),
            (r#"{"type":"button","streamId":1,"seq":2,"button":5,"down":true,"x":1,"y":2}"#, Input::Button { stream_id: 1, seq: 2, button: MouseButton::Forward, down: true, at: Some((1, 2)) }),
            (r#"{"type":"button","streamId":1,"seq":3,"button":1,"down":false,"x":null,"y":null}"#, Input::Button { stream_id: 1, seq: 3, button: MouseButton::Left, down: false, at: None }),
            (r#"{"type":"scroll","streamId":1,"dx":0,"dy":-120}"#, Input::Scroll { stream_id: 1, dx: 0, dy: -120 }),
            (r#"{"type":"key","streamId":1,"seq":4,"usage":225,"down":true}"#, Input::Key { stream_id: 1, seq: 4, usage: 0xE1, down: true }),
            (r#"{"type":"text","streamId":1,"seq":5,"text":"Grüße"}"#, Input::Text { stream_id: 1, seq: 5, text: "Grüße".into() }),
            (r#"{"type":"release","streamId":1,"seq":6,"keySeq":7}"#, Input::Release { stream_id: 1, seq: 6, key_seq: 7 }),
            (
                r#"{"type":"gamepad","streamId":1,"seq":8,"pad":2,"buttons":4660,"leftTrigger":1,"rightTrigger":255,"leftX":-32768,"leftY":32767,"rightX":5,"rightY":-5}"#,
                Input::Gamepad { stream_id: 1, seq: 8, pad: 2, state },
            ),
        ] {
            assert_eq!(read(&format!(r#"{{"type":"input","input":{sent}}}"#)), Ok(Control::Input(expected)));
        }
    }

    #[test]
    fn numbers_too_big_for_their_field_are_capped() {
        let stats = r#"{"type":"senderStats","streamId":1,"bitrateKbps":900000,"fps10":-5,"encodeMs10":70000,"sendMs10":0}"#;
        assert_eq!(read(stats), Ok(Control::SenderStats { stream_id: 1, bitrate_kbps: 65_535, fps10: 0, encode_ms10: 65_535, send_ms10: 0 }));
        let report = r#"{"type":"streamReport","streamId":5,"windowMs":900000,"fragments":900000,"resendRequests":900000,"lostFrames":900000,"jitterMs10":900000}"#;
        assert_eq!(read(report), Ok(Control::StreamReport { stream_id: 5, window_ms: 65_535, fragments: 65_535, resend_requests: 65_535, lost_frames: 65_535, jitter_ms10: 65_535 }));
    }

    #[test]
    fn a_seq_keeps_its_bits_when_the_kotlin_int_wrapped() {
        let pointer = r#"{"type":"input","input":{"type":"pointer","streamId":1,"seq":-1,"x":0,"y":0}}"#;
        assert_eq!(read(pointer), Ok(Control::Input(Input::Pointer { stream_id: 1, seq: u32::MAX, x: 0, y: 0 })));
    }

    #[test]
    fn refusals_and_unsubscribes_are_read() {
        assert_eq!(read(r#"{"type":"subscribeRefused","streamId":9,"reason":"busy"}"#), Ok(Control::SubscribeRefused { stream_id: 9, reason: Refusal::Busy }));
        assert_eq!(read(r#"{"type":"unsubscribe","streamId":3}"#), Ok(Control::Unsubscribe(3)));
    }

    #[test]
    fn messages_the_core_makes_itself_are_refused() {
        for sent in [r#"{"type":"ping"}"#, r#"{"type":"bye"}"#, r#"{"type":"nack","streamId":1,"frameId":1,"indexes":[]}"#, r#"{"type":"warp"}"#] {
            assert!(read(sent).is_err(), "{sent}");
        }
        assert!(read(r#"{"type":"unsubscribe"}"#).is_err());
    }

    #[test]
    fn an_event_carries_its_fields_beside_the_device() {
        let desk = Device::new(&"ab".repeat(32), "Desk", Some("10.0.0.2:47200"));
        let rumble = event(&Event::Rumble { device: desk.clone(), stream_id: 1, pad: 0, large: 255, small: 3 }).unwrap();
        assert_eq!(rumble, json!({ "event": "rumble", "device": device(&desk), "streamId": 1, "pad": 0, "large": 255, "small": 3 }));
        assert_eq!(event(&Event::LinkResumed(desk)), None);
    }
}
