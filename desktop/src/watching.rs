use crate::hub::{Input, now_ms, now_ns};
use crate::player::{self, PlayerConfig, PlayerHandle, PlayerInput};
use manifold_protocol::control::{Control, DEFAULT_FPS, FeedInfo, MAX_ALPHA_HEIGHT, MAX_ALPHA_WIDTH, MAX_DIMENSION, MAX_FPS, Subscribe};
use manifold_protocol::devices::Device;
use manifold_protocol::endpoint::Endpoint;
use manifold_protocol::stream::{KeyframeRequests, StreamProfile};
use manifold_protocol::video::FrameBuffer;
use std::sync::mpsc::Sender;

const REPORT_EVERY_NS: i64 = 500_000_000;
const UNKNOWN_RTT_MS: f64 = 20.0;
// Long enough to ride out a radio stall of about 150 ms.
const MIN_NACK_INTERVAL_NS: i64 = 10_000_000;
// A turning phone can report a size or two on the way, and each new stream costs its encoder a restart.
const RESHAPE_AFTER_MS: i64 = 250;

pub struct ViewerSession {
    pub stream_id: u16,
    pub device_key: String,
    pub feed_name: String,
    label: String,
    device_name: String,
    sound_only: bool,
    with_audio: bool,
    request: Subscribe,
    reshape: Option<Reshape>,
    player_id: u16,
    buffer: FrameBuffer,
    keyframes: KeyframeRequests,
    player: PlayerHandle,
    pub frames: u64,
    report_start: i64,
    report_fragments: u32,
    report_resends: u32,
    report_lost_base: u64,
}

struct Reshape {
    width: u16,
    height: u16,
    since: i64,
}

struct Preview {
    stream_id: u16,
    feed_name: String,
    alpha: bool,
    player: PlayerHandle,
}

pub struct Watching {
    pub sessions: Vec<ViewerSession>,
    previews: Vec<Preview>,
    last_stream_id: u16,
    events: Sender<Input>,
    pub changed: bool,
}

fn saturate(value: u64) -> u16 {
    value.min(u16::MAX as u64) as u16
}

impl Watching {
    pub fn new(events: Sender<Input>) -> Self {
        Self { sessions: Vec::new(), previews: Vec::new(), last_stream_id: 0, events, changed: false }
    }

    pub fn next_stream_id(&mut self) -> u16 {
        self.last_stream_id = self.last_stream_id % 0xFFFF + 1;
        self.last_stream_id
    }

    pub fn previewing(&self, feed: &str) -> bool {
        self.previews.iter().any(|preview| preview.feed_name == feed)
    }

    pub fn preview(&mut self, stream_id: u16, feed: &str, title: String, width: u16, height: u16, alpha: bool) {
        let config = PlayerConfig {
            stream_id,
            title,
            width: width as u32,
            height: height as u32,
            alpha,
            sound_only: false,
            with_audio: false,
            audio_buffer_ms: 0,
            hidden_from_capture: true,
        };
        let player = player::spawn(config, self.events.clone());
        self.previews.push(Preview { stream_id, feed_name: feed.to_string(), alpha, player });
        self.changed = true;
    }

    pub fn preview_video(&mut self, stream_id: u16, alpha: bool, data: Vec<u8>, keyframe: bool) {
        if let Some(preview) = self.previews.iter_mut().find(|preview| preview.stream_id == stream_id) {
            if preview.alpha != alpha {
                preview.alpha = alpha;
                preview.player.send(PlayerInput::Alpha(alpha));
            }
            preview.player.send(PlayerInput::Video { data, keyframe });
        }
    }

    pub fn close_preview(&mut self, stream_id: u16) -> Option<String> {
        let index = self.previews.iter().position(|preview| preview.stream_id == stream_id)?;
        self.changed = true;
        Some(self.previews.remove(index).feed_name)
    }

    pub fn keep_previews(&mut self, keep: impl Fn(&str) -> bool) {
        let before = self.previews.len();
        self.previews.retain(|preview| keep(&preview.feed_name));
        self.changed |= self.previews.len() != before;
    }

    pub fn of(&self, device_key: &str, feed: &str) -> Option<&ViewerSession> {
        self.sessions.iter().find(|session| session.device_key == device_key && session.feed_name == feed)
    }

    pub fn watch(&mut self, device: &Device, feed: &FeedInfo, profile: StreamProfile, endpoint: &mut Endpoint) {
        if self.of(&device.public_key, &feed.name).is_some() {
            return;
        }
        let alpha = feed.has_alpha && !feed.sound_only;
        let (width, height) = request_size(feed, alpha);
        let fps = if feed.fps > 0 { feed.fps.clamp(1, MAX_FPS) } else { DEFAULT_FPS };
        let kbps = request_kbps(width, height, alpha, fps, profile);
        let stream_id = self.next_stream_id();
        let title = format!("{} · {}", feed.label(), device.name);
        let player = player::spawn(
            PlayerConfig {
                stream_id,
                title,
                width: width as u32,
                height: height as u32,
                alpha,
                sound_only: feed.sound_only,
                with_audio: feed.has_audio,
                audio_buffer_ms: audio_buffer_ms(profile),
                hidden_from_capture: false,
            },
            self.events.clone(),
        );
        let request = Subscribe { stream_id, feed: feed.name.clone(), width, height, bitrate_kbps: kbps, audio: feed.has_audio, fps, alpha };
        endpoint.send_to(&device.public_key, &Control::Subscribe(request.clone()));
        if !feed.sound_only {
            endpoint.send_to(&device.public_key, &Control::KeyframeRequest(stream_id));
        }
        self.sessions.push(ViewerSession {
            stream_id,
            device_key: device.public_key.clone(),
            feed_name: feed.name.clone(),
            label: feed.label().to_string(),
            device_name: device.name.clone(),
            sound_only: feed.sound_only,
            with_audio: feed.has_audio,
            request,
            reshape: None,
            player_id: stream_id,
            buffer: FrameBuffer::default(),
            keyframes: KeyframeRequests::default(),
            player,
            frames: 0,
            report_start: now_ns(),
            report_fragments: 0,
            report_resends: 0,
            report_lost_base: 0,
        });
        self.changed = true;
    }

    pub fn player_closed(&mut self, player_id: u16, endpoint: &mut Endpoint) {
        self.stop_where(endpoint, |session| session.player_id == player_id);
    }

    // The sender fits its picture into the size that was asked for, so a feed that turned would stay small between bars.
    // A new stream in the new shape replaces the old one, and the window stays.
    fn reshape(&mut self, now_ms: i64, profile: StreamProfile, endpoint: &mut Endpoint) {
        for index in 0..self.sessions.len() {
            let Some(reshape) = self.sessions[index].reshape.take_if(|reshape| now_ms - reshape.since >= RESHAPE_AFTER_MS) else { continue };
            let stream_id = self.next_stream_id();
            let session = &mut self.sessions[index];
            endpoint.send_to(&session.device_key, &Control::Unsubscribe(session.stream_id));
            session.stream_id = stream_id;
            let request = &mut session.request;
            (request.stream_id, request.width, request.height) = (stream_id, reshape.width, reshape.height);
            request.bitrate_kbps = request_kbps(request.width, request.height, request.alpha, request.fps, profile);
            endpoint.send_to(&session.device_key, &Control::Subscribe(request.clone()));
            endpoint.send_to(&session.device_key, &Control::KeyframeRequest(stream_id));
            session.buffer = FrameBuffer::default();
            session.keyframes = KeyframeRequests::default();
            session.report_lost_base = 0;
            session.player.send(PlayerInput::Resumed);
        }
    }

    pub fn stop(&mut self, stream_id: u16, endpoint: &mut Endpoint) {
        let Some(index) = self.sessions.iter().position(|session| session.stream_id == stream_id) else { return };
        let session = self.sessions.remove(index);
        endpoint.send_to(&session.device_key, &Control::Unsubscribe(stream_id));
        self.changed = true;
    }

    pub fn stop_where(&mut self, endpoint: &mut Endpoint, test: impl Fn(&ViewerSession) -> bool) {
        let ids: Vec<u16> = self.sessions.iter().filter(|session| test(session)).map(|session| session.stream_id).collect();
        for id in ids {
            self.stop(id, endpoint);
        }
    }

    pub fn wants_fast_poll(&self) -> bool {
        !self.sessions.is_empty()
    }

    pub fn on_video(&mut self, device: &Device, stream_id: u16, fragment: &[u8]) {
        let Some(session) = self.sessions.iter_mut().find(|session| session.stream_id == stream_id && session.device_key == device.public_key) else {
            return;
        };
        session.report_fragments += 1;
        let assembled = session.buffer.add(fragment, now_ns());
        let first = session.frames == 0;
        for frame in assembled {
            session.player.send(PlayerInput::Video { data: frame.frame.encoded, keyframe: frame.frame.keyframe });
            session.frames += 1;
        }
        self.changed |= first && session.frames > 0;
    }

    pub fn on_audio(&mut self, device: &Device, stream_id: u16, timestamp: i32, frame: Vec<u8>) {
        let Some(session) = self.sessions.iter_mut().find(|session| session.stream_id == stream_id && session.device_key == device.public_key) else {
            return;
        };
        if !session.with_audio {
            return;
        }
        session.player.send(PlayerInput::Audio { timestamp, frame });
        if session.sound_only && session.frames == 0 {
            session.frames = 1;
            self.changed = true;
        }
    }

    // Called every few milliseconds because a missing piece is only waited for a few frames.
    pub fn poll(&mut self, now: i64, profile: StreamProfile, endpoint: &mut Endpoint) {
        endpoint.poll_audio();
        let mut first_frames = false;
        for session in &mut self.sessions {
            let round_trip = endpoint.rtt_ms(&session.device_key).unwrap_or(UNKNOWN_RTT_MS);
            session.buffer.max_wait = profile.hold_ms() as i64 * 1_000_000;
            session.buffer.keyframe_max_wait = profile.keyframe_wait_ms() as i64 * 1_000_000;
            session.buffer.nack_interval = ((round_trip * 1_000_000.0) as i64 * 13 / 10).max(MIN_NACK_INTERVAL_NS);
            let result = session.buffer.poll(now);
            for missing in result.missing {
                session.report_resends += if missing.indexes.is_empty() { 1 } else { missing.indexes.len() as u32 };
                endpoint.send_to(&session.device_key, &Control::Nack { stream_id: session.stream_id, frame_id: missing.frame_id, indexes: missing.indexes });
            }
            let had_frames = session.frames > 0;
            for frame in result.frames {
                session.player.send(PlayerInput::Video { data: frame.frame.encoded, keyframe: frame.frame.keyframe });
                session.frames += 1;
            }
            first_frames |= !had_frames && session.frames > 0;
            if now - session.report_start >= REPORT_EVERY_NS {
                let report = Control::StreamReport {
                    stream_id: session.stream_id,
                    window_ms: saturate(((now - session.report_start) / 1_000_000) as u64),
                    fragments: saturate(session.report_fragments as u64),
                    resend_requests: saturate(session.report_resends as u64),
                    lost_frames: saturate(session.buffer.lost_frames - session.report_lost_base),
                    jitter_ms10: 0,
                };
                endpoint.send_to(&session.device_key, &report);
                session.report_start = now;
                session.report_fragments = 0;
                session.report_resends = 0;
                session.report_lost_base = session.buffer.lost_frames;
            }
        }
        self.changed |= first_frames;
    }

    // The first request may be lost, so it is repeated while the picture waits.
    pub fn tick(&mut self, now_ms: i64, profile: StreamProfile, endpoint: &mut Endpoint) {
        self.reshape(now_ms, profile, endpoint);
        for session in &mut self.sessions {
            if session.sound_only {
                continue;
            }
            let needed = session.buffer.needs_keyframe;
            let repairing = session.buffer.repairing_keyframe();
            if session.keyframes.due(now_ms, needed, repairing) {
                endpoint.send_to(&session.device_key, &Control::KeyframeRequest(session.stream_id));
            }
        }
    }

    pub fn on_link_resumed(&mut self, device: &Device) {
        for session in self.sessions.iter().filter(|session| session.device_key == device.public_key) {
            session.player.send(PlayerInput::Resumed);
        }
    }

    pub fn on_feeds(&mut self, device: &Device, feeds: &[FeedInfo], endpoint: &mut Endpoint) {
        self.stop_where(endpoint, |session| session.device_key == device.public_key && !feeds.iter().any(|feed| feed.name == session.feed_name));
        for session in self.sessions.iter_mut().filter(|session| session.device_key == device.public_key) {
            let Some(feed) = feeds.iter().find(|feed| feed.name == session.feed_name) else { continue };
            if feed.label() != session.label {
                session.label = feed.label().to_string();
                session.player.send(PlayerInput::Retitle(format!("{} · {}", session.label, session.device_name)));
            }
            let (width, height) = request_size(feed, session.request.alpha);
            if session.sound_only || feed.width == 0 || feed.height == 0 || same_shape((width, height), (session.request.width, session.request.height)) {
                session.reshape = None;
            } else if session.reshape.as_ref().is_none_or(|reshape| (reshape.width, reshape.height) != (width, height)) {
                session.reshape = Some(Reshape { width, height, since: now_ms() });
            }
        }
    }
}

fn request_size(feed: &FeedInfo, alpha: bool) -> (u16, u16) {
    let (max_width, max_height) = if alpha { (MAX_ALPHA_WIDTH, MAX_ALPHA_HEIGHT) } else { (MAX_DIMENSION, MAX_DIMENSION) };
    (if feed.width > 0 { feed.width } else { 1280 }.clamp(1, max_width), if feed.height > 0 { feed.height } else { 720 }.clamp(1, max_height))
}

fn same_shape(a: (u16, u16), b: (u16, u16)) -> bool {
    let (one, other) = (a.0 as u64 * b.1 as u64, a.1 as u64 * b.0 as u64);
    one.abs_diff(other) * 50 <= one.max(other)
}

pub fn request_kbps(width: u16, height: u16, alpha: bool, fps: u8, profile: StreamProfile) -> u16 {
    let pixels = width as u64 * height as u64 * if alpha { 2 } else { 1 } * fps as u64;
    (pixels * 7 / 100 / 1000 * profile.bitrate_percent() as u64 / 100).clamp(500, 20_000) as u16
}

// Sound has no frame buffer of its own, so its jitter buffer follows the same delay setting.
fn audio_buffer_ms(profile: StreamProfile) -> usize {
    match profile {
        StreamProfile::LowLatency => 60,
        StreamProfile::Balanced => 120,
        StreamProfile::Smooth => 300,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use manifold_protocol::crypto::KeyPair;
    use manifold_protocol::devices::{DeviceBook, Identity};

    fn phone_screen(width: u16, height: u16) -> FeedInfo {
        FeedInfo { name: "Screen".into(), width, height, fps: 30, ..Default::default() }
    }

    fn watching_phone() -> (Watching, Device, Endpoint) {
        let identity = Identity { keys: KeyPair::generate(), name: "PC".into() };
        let endpoint = Endpoint::new(identity, DeviceBook::new(None, |_| {}), || 0, || 0);
        let mut watching = Watching::new(std::sync::mpsc::channel().0);
        let stream_id = watching.next_stream_id();
        let request = Subscribe { stream_id, feed: "Screen".into(), width: 1080, height: 1920, bitrate_kbps: 4000, audio: true, fps: 30, alpha: false };
        watching.sessions.push(ViewerSession {
            stream_id,
            device_key: "phone".into(),
            feed_name: "Screen".into(),
            label: "Screen".into(),
            device_name: "Phone".into(),
            sound_only: false,
            with_audio: true,
            request,
            reshape: None,
            player_id: stream_id,
            buffer: FrameBuffer::default(),
            keyframes: KeyframeRequests::default(),
            player: PlayerHandle::unattached(),
            frames: 12,
            report_start: 0,
            report_fragments: 0,
            report_resends: 0,
            report_lost_base: 0,
        });
        (watching, Device::new("phone", "Phone", None), endpoint)
    }

    #[test]
    fn a_turned_feed_gets_a_new_stream_in_the_same_window() {
        let (mut watching, phone, mut endpoint) = watching_phone();
        watching.on_feeds(&phone, &[phone_screen(1920, 1080)], &mut endpoint);
        watching.tick(now_ms(), StreamProfile::Balanced, &mut endpoint);
        assert_eq!(watching.sessions[0].stream_id, 1, "the size has to settle first");

        watching.tick(now_ms() + RESHAPE_AFTER_MS, StreamProfile::Balanced, &mut endpoint);
        let session = &watching.sessions[0];
        assert_eq!((session.stream_id, session.request.stream_id), (2, 2));
        assert_eq!((session.request.width, session.request.height), (1920, 1080));
        assert!(session.request.audio);
        assert_eq!(session.player_id, 1);

        watching.player_closed(1, &mut endpoint);
        assert!(watching.sessions.is_empty());
    }

    #[test]
    fn a_feed_that_turns_back_at_once_keeps_its_stream() {
        let (mut watching, phone, mut endpoint) = watching_phone();
        watching.on_feeds(&phone, &[phone_screen(1920, 1080)], &mut endpoint);
        watching.on_feeds(&phone, &[phone_screen(1080, 1920)], &mut endpoint);
        watching.tick(now_ms() + RESHAPE_AFTER_MS, StreamProfile::Balanced, &mut endpoint);
        assert_eq!(watching.sessions[0].stream_id, 1);
    }

    #[test]
    fn a_rounded_or_unknown_size_is_not_a_new_shape() {
        let (mut watching, phone, mut endpoint) = watching_phone();
        for feed in [phone_screen(1078, 1920), phone_screen(540, 960), phone_screen(0, 0)] {
            watching.on_feeds(&phone, &[feed], &mut endpoint);
            watching.tick(now_ms() + RESHAPE_AFTER_MS, StreamProfile::Balanced, &mut endpoint);
            assert_eq!(watching.sessions[0].stream_id, 1);
        }
    }
}
