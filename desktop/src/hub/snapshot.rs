use super::{Hub, HelperState, now_ms};
use crate::capture::{ShareKind, Shareable};
use crate::discovery::Nearby;
use manifold_protocol::control::{FeedInfo, Refusal};
use manifold_protocol::crypto::readable_fingerprint;
use manifold_protocol::devices::Device;
use manifold_protocol::stream::StreamProfile;

#[derive(Clone, PartialEq, Debug)]
pub enum Pairing {
    None,
    Connecting(String),
    CodeShown { remote_name: String, code: String, confirmed: bool },
    Failed(String),
}

#[derive(Clone, Debug)]
pub enum PublicAddress {
    Unknown,
    Looking,
    Found(String),
    Failed,
}

#[derive(Clone)]
pub struct DeviceView {
    pub key: String,
    pub name: String,
    pub online: bool,
    pub latency: Option<i64>,
    pub receive: bool,
    pub send: bool,
    pub send_camera: bool,
    pub send_spout: bool,
    pub control: bool,
    pub clipboard: bool,
    pub address: String,
    pub fingerprint: String,
    pub offered: usize,
    pub refused: Vec<String>,
}

#[derive(Clone)]
pub struct FeedView {
    pub name: String,
    pub label: String,
    pub detail: String,
    pub sound_only: bool,
    pub watching: bool,
}

#[derive(Clone)]
pub struct WatchGroup {
    pub device_key: String,
    pub name: String,
    pub online: bool,
    pub latency: Option<i64>,
    pub feeds: Vec<FeedView>,
}

#[derive(Clone)]
pub struct ShareView {
    pub feed: String,
    pub label: String,
    pub detail: String,
    pub kind: ShareKind,
    pub watching: usize,
    pub watched_here: bool,
    pub can_watch_here: bool,
}

#[derive(Clone)]
pub struct Controller {
    pub key: String,
    pub name: String,
    pub share: String,
}

#[derive(Clone)]
pub struct Snapshot {
    pub listening: bool,
    pub port_taken: bool,
    pub addresses: Vec<String>,
    pub fingerprint: String,
    pub pairing_left_ms: i64,
    pub pairing: Pairing,
    pub devices: Vec<DeviceView>,
    pub watch: Vec<WatchGroup>,
    pub shares: Vec<ShareView>,
    pub controllers: Vec<Controller>,
    pub pads_need_driver: bool,
    pub can_watch: usize,
    pub paused: bool,
    pub problem: Option<String>,
    pub nearby: Vec<Nearby>,
    pub picker: Option<Vec<Shareable>>,
    pub public_address: PublicAddress,
    pub profile: StreamProfile,
    pub offer_cameras: bool,
    pub close_to_tray: bool,
    pub autostart: bool,
    pub in_program_files: bool,
    pub admin_input: HelperState,
    pub secure_desktop: HelperState,
    pub secure_outdated: bool,
}

impl Hub {
    pub(super) fn snapshot(&mut self) -> Snapshot {
        let now = now_ms();
        let book: Vec<Device> = self.endpoint.book().devices().to_vec();
        let devices = book
            .iter()
            .map(|device| {
                let online = self.online.contains(&device.public_key);
                DeviceView {
                    key: device.public_key.clone(),
                    name: device.name.clone(),
                    online,
                    latency: self.latency.get(&device.public_key).copied().filter(|_| online),
                    receive: device.receive,
                    send: device.send,
                    send_camera: device.send_camera,
                    send_spout: device.send_spout,
                    control: device.control,
                    clipboard: device.clipboard,
                    address: device.address.clone().unwrap_or_default(),
                    fingerprint: readable_fingerprint(&device.fingerprint()),
                    offered: self.remote_feeds.get(&device.public_key).map(Vec::len).unwrap_or(0),
                    refused: self.refused.get(&device.public_key).map(|list| list.iter().map(|(feed, reason)| refusal_text(feed, *reason)).collect()).unwrap_or_default(),
                }
            })
            .collect();
        let watch = book
            .iter()
            .filter(|device| device.receive)
            .map(|device| {
                let online = self.online.contains(&device.public_key);
                let feeds = if online { self.remote_feeds.get(&device.public_key).cloned().unwrap_or_default() } else { vec![] };
                WatchGroup {
                    device_key: device.public_key.clone(),
                    name: device.name.clone(),
                    online,
                    latency: self.latency.get(&device.public_key).copied().filter(|_| online),
                    feeds: feeds
                        .iter()
                        .map(|feed| {
                            let session = self.watching.of(&device.public_key, &feed.name);
                            FeedView {
                                name: feed.name.clone(),
                                label: feed.label().to_string(),
                                detail: feed_detail(feed, session.map(|session| session.frames)),
                                sound_only: feed.sound_only,
                                watching: session.is_some(),
                            }
                        })
                        .collect(),
                }
            })
            .collect();
        let shares = self
            .sharing
            .shared
            .iter()
            .map(|window| ShareView {
                feed: window.feed_name.clone(),
                label: window.label().to_string(),
                detail: share_detail(window),
                kind: window.kind,
                watching: window.device_watchers(),
                watched_here: window.watched_here(),
                can_watch_here: self.sharing.can_watch_here(&window.feed_name),
            })
            .collect();
        Snapshot {
            listening: self.listening.is_some(),
            port_taken: self.port_taken,
            addresses: if self.listening.is_some() { self.addresses.clone() } else { vec![] },
            fingerprint: readable_fingerprint(&self.endpoint.identity().fingerprint()),
            pairing_left_ms: if self.pairing_open_until != 0 { (self.pairing_open_until - now).max(0) } else { 0 },
            pairing: self.pairing.clone(),
            can_watch: book.iter().filter(|device| device.send || device.send_camera || device.send_spout).count(),
            devices,
            watch,
            shares,
            controllers: self.sharing.controllers(&self.endpoint).into_iter().map(|(key, name, share)| Controller { key, name, share }).collect(),
            pads_need_driver: self.sharing.pads_need_driver(),
            paused: self.sharing.paused,
            problem: self.sharing.problem.clone(),
            nearby: {
                let known: Vec<String> = book.iter().map(|device| device.fingerprint().chars().take(16).collect()).collect();
                self.discovery.current(now).into_iter().filter(|found| !known.contains(&found.id)).collect()
            },
            picker: self.picker.clone(),
            public_address: self.public_address.clone(),
            profile: self.settings.stream_profile,
            offer_cameras: self.settings.offer_cameras,
            close_to_tray: self.settings.close_to_tray,
            autostart: self.autostart,
            in_program_files: self.in_program_files,
            admin_input: self.admin_input,
            secure_desktop: self.secure_desktop,
            secure_outdated: self.secure_desktop.on && crate::secure::outdated(),
        }
    }
}

fn feed_detail(feed: &FeedInfo, frames: Option<u64>) -> String {
    match (frames, feed.sound_only) {
        (Some(0), true) => return "Waiting for the sound".into(),
        (Some(_), true) => return "Playing".into(),
        (Some(0), false) => return "Waiting for the first picture".into(),
        (Some(_), false) => return "Playing in its own window".into(),
        (None, true) => return "Sound only".into(),
        (None, false) => {}
    }
    let mut parts = Vec::new();
    if feed.width > 0 && feed.height > 0 {
        parts.push(format!("{} x {}", feed.width, feed.height));
    }
    if feed.fps > 0 {
        parts.push(format!("{} fps", feed.fps));
    }
    if feed.has_audio {
        parts.push("sound".into());
    }
    parts.join(" · ")
}

fn share_detail(window: &crate::sharing::SharedWindow) -> String {
    // A display's name already says what it is.
    let mut parts: Vec<String> = match window.kind {
        ShareKind::Display => vec![],
        ShareKind::Camera => vec!["Camera".into()],
        ShareKind::Spout => vec!["Spout".into()],
        ShareKind::Lantern => vec!["Lantern".into()],
        ShareKind::Window if window.process.is_empty() => vec![],
        ShareKind::Window => vec![window.process.clone()],
    };
    if !window.sound.picture() {
        parts.push("sound only".into());
    } else {
        if window.sound.heard() {
            parts.push("sound".into());
        }
        parts.push(format!("{} fps", window.frame_rate));
        if window.with_alpha {
            parts.push("transparent".into());
        }
        if !window.show_cursor && !matches!(window.kind, ShareKind::Camera | ShareKind::Spout | ShareKind::Lantern) {
            parts.push("no pointer".into());
        }
        if window.hide_frame {
            parts.push("no title bar".into());
        }
    }
    let kind = match window.kind {
        ShareKind::Window => "window",
        ShareKind::Display => "display",
        ShareKind::Camera => "camera",
        ShareKind::Spout | ShareKind::Lantern => "sender",
    };
    parts.push(match (window.present(), window.device_watchers()) {
        (false, _) => format!("waiting for the {kind}"),
        (true, 0) => "nobody watching".into(),
        (true, count) => format!("{count} watching"),
    });
    parts.join(" · ")
}

fn refusal_text(feed: &str, reason: Refusal) -> String {
    match reason {
        Refusal::NotShared => format!("{feed}: that device has not allowed this one to watch. Turn it on for this PC there."),
        Refusal::NotFound => format!("{feed}: that device no longer has this feed."),
        Refusal::Busy => format!("{feed}: that device is already sending as many streams as it allows."),
        Refusal::Failed => format!("{feed}: that device could not start sending it."),
    }
}

#[cfg(test)]
mod tests {
    use super::feed_detail;
    use manifold_protocol::control::FeedInfo;

    #[test]
    fn a_feed_nobody_plays_lists_its_size_rate_and_sound() {
        let feed = FeedInfo { width: 1920, height: 1080, fps: 30, has_audio: true, ..Default::default() };
        assert_eq!(feed_detail(&feed, None), "1920 x 1080 · 30 fps · sound");
    }

    #[test]
    fn a_played_feed_says_whether_its_picture_has_come() {
        let feed = FeedInfo { width: 1280, height: 720, fps: 60, ..Default::default() };
        assert_eq!(feed_detail(&feed, Some(0)), "Waiting for the first picture");
        assert_eq!(feed_detail(&feed, Some(12)), "Playing in its own window");
    }

    #[test]
    fn a_sound_only_feed_says_so() {
        let feed = FeedInfo { has_audio: true, sound_only: true, ..Default::default() };
        assert_eq!(feed_detail(&feed, None), "Sound only");
        assert_eq!(feed_detail(&feed, Some(0)), "Waiting for the sound");
        assert_eq!(feed_detail(&feed, Some(3)), "Playing");
    }
}
