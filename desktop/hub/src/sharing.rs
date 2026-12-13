use crate::capture::{Capture, ListPurpose, ShareKind, Shareable, StartRequest};
use crate::hub::{Input as HubInput, local_clock, now_ns};
use crate::remote::{RemoteInput, Target};
use manifold_protocol::clipboard::{self, Assembler};
use manifold_protocol::control::{
    Control, DEFAULT_FPS, FeedInfo, Input, MAX_ALPHA_HEIGHT, MAX_ALPHA_WIDTH, MAX_CLIPBOARD_BYTES, MAX_NAME_LENGTH, Refusal, Subscribe,
};
use manifold_protocol::devices::Device;
use manifold_protocol::endpoint::Endpoint;
use manifold_protocol::stream::{RateControl, RetransmitStore};
use manifold_protocol::video::{self, Frame};
use serde_json::{Map, Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::mpsc::Sender;

const MAX_STREAMS_PER_DEVICE: usize = 4;
const MAX_STREAMS: usize = 8;
const MIN_SIZE: i32 = 160;
const MAX_SIZE: i32 = 3840;
const KEYFRAME_COALESCE_NS: i64 = 400_000_000;
const MIN_BITRATE_KBPS: u32 = 500;
const MAX_BITRATE_KBPS: u32 = 20_000;
const FLOOR_BITRATE_KBPS: u32 = 200;
const CHECK_EVERY_MS: i64 = 2000;
const MAX_SAVED_SHARES: usize = 32;
const MAX_SAVED_TEXT: usize = 512;
const MAX_ACTIVITY: usize = 30;

pub const SHARE_FRAME_RATES: [i32; 4] = [24, DEFAULT_FPS as i32, 45, 60];

pub struct Watcher {
    pub device_key: String,
    pub stream_id: u16,
    wants_sound: bool,
    rate: RateControl,
}

impl Watcher {
    fn is_stream(&self, device_key: &str, stream_id: u16) -> bool {
        self.device_key == device_key && self.stream_id == stream_id
    }
}

pub struct SharedWindow {
    // What devices subscribe by. It is fixed when the window is shared, however the window's title changes after that.
    pub feed_name: String,
    pub shown_title: String,
    seen_title: String,
    // What the window was called when it was shared, kept so it still finds the window after the title changes.
    title: String,
    pub process: String,
    window_class: String,
    pub with_audio: bool,
    pub kind: ShareKind,
    pub sound_only: bool,
    pub show_cursor: bool,
    // Crops a window to its client area. Shares saved before the option existed keep their frame.
    pub hide_frame: bool,
    pub with_alpha: bool,
    pub frame_rate: i32,
    capturing_alpha: bool,
    // The same camera on another USB port has another id, so the name is the fallback when matching.
    device: String,
    pub handle: i64,
    pub width: i32,
    pub height: i32,
    pub watchers: Vec<Watcher>,
    store: RetransmitStore,
    capturing: bool,
    stream_width: i32,
    stream_height: i32,
    cursor_captured: bool,
    capture_votes: u8,
    last_keyframe_at: i64,
    next_frame: i32,
}

impl SharedWindow {
    pub fn present(&self) -> bool {
        self.handle != 0
    }

    pub fn label(&self) -> &str {
        if self.shown_title.is_empty() { &self.feed_name } else { &self.shown_title }
    }

    fn is_watched_by(&self, device_key: &str, stream_id: u16) -> bool {
        self.watchers.iter().any(|watcher| watcher.is_stream(device_key, stream_id))
    }

    fn target(&self) -> Target {
        Target { kind: self.kind, handle: self.handle, client_only: self.hide_frame, stream_width: self.stream_width, stream_height: self.stream_height }
    }

    fn new(feed_name: String, title: String, process: String, window_class: String, with_audio: bool, kind: ShareKind) -> Self {
        Self {
            feed_name,
            shown_title: String::new(),
            seen_title: String::new(),
            title,
            process,
            window_class,
            with_audio,
            kind,
            sound_only: false,
            show_cursor: true,
            hide_frame: false,
            with_alpha: false,
            frame_rate: DEFAULT_FPS as i32,
            capturing_alpha: false,
            device: String::new(),
            handle: 0,
            width: 1280,
            height: 720,
            watchers: Vec::new(),
            store: RetransmitStore::default(),
            capturing: false,
            stream_width: 0,
            stream_height: 0,
            cursor_captured: false,
            capture_votes: 0,
            last_keyframe_at: -(1 << 60),
            next_frame: 0,
        }
    }
}

fn cut_utf16(text: &str, units: usize) -> String {
    let taken: Vec<u16> = text.encode_utf16().take(units).collect();
    String::from_utf16_lossy(&taken)
}

pub fn feed_label_for(window: &Shareable, sound_only: bool) -> String {
    // Every display plays the same sound, so one that is shared alone is named for the computer.
    if sound_only && window.kind == ShareKind::Display {
        return "PC sound".into();
    }
    const SUFFIX: &str = " (sound)";
    let room = MAX_NAME_LENGTH - 4 - if sound_only { SUFFIX.len() } else { 0 };
    let cleaned: String = window.label().chars().map(|c| if (c as u32) < 0x20 || c as u32 == 0x7F { ' ' } else { c }).collect();
    let mut base = cleaned.trim().to_string();
    if base.is_empty() {
        base = window.process.clone();
    }
    if base.encode_utf16().count() > room {
        base = cut_utf16(&base, room).trim_end().to_string();
    }
    if sound_only { format!("{base}{SUFFIX}") } else { base }
}

// Finds again a window that was shared before, the way OBS does: the same executable is required, then an exact title
// wins, and otherwise any window of the same class. The title alone would lose a browser window whenever the page changes.
fn find_window<'a>(share: &SharedWindow, candidates: &[&'a Shareable]) -> Option<&'a Shareable> {
    let same_app: Vec<&&Shareable> = candidates.iter().filter(|window| window.process.eq_ignore_ascii_case(&share.process)).collect();
    if let Some(window) = same_app.iter().find(|window| window.title == share.title) {
        return Some(window);
    }
    if share.window_class.is_empty() {
        return None;
    }
    same_app.into_iter().find(|window| window.window_class == share.window_class).copied()
}

fn find_share<'a>(share: &SharedWindow, open: &[&'a Shareable]) -> Option<&'a Shareable> {
    let candidates: Vec<&Shareable> = open.iter().filter(|entry| entry.kind == share.kind).copied().collect();
    match share.kind {
        ShareKind::Display | ShareKind::Spout | ShareKind::Lantern => candidates.into_iter().find(|entry| entry.title == share.title),
        ShareKind::Camera => candidates
            .iter()
            .find(|entry| entry.device == share.device)
            .or_else(|| candidates.iter().find(|entry| entry.title == share.title))
            .copied(),
        ShareKind::Window => find_window(share, &candidates),
    }
}

fn encode_shares(shares: &[SharedWindow]) -> String {
    let list: Vec<Value> = shares
        .iter()
        .map(|window| {
            let mut entry = Map::new();
            entry.insert("name".into(), json!(window.feed_name));
            entry.insert("title".into(), json!(window.title));
            entry.insert("process".into(), json!(window.process));
            entry.insert("class".into(), json!(window.window_class));
            entry.insert("audio".into(), json!(window.with_audio));
            entry.insert("display".into(), json!(window.kind == ShareKind::Display));
            if window.kind == ShareKind::Camera {
                entry.insert("camera".into(), json!(true));
                entry.insert("device".into(), json!(window.device));
            }
            if matches!(window.kind, ShareKind::Spout | ShareKind::Lantern) {
                entry.insert(if window.kind == ShareKind::Spout { "spout" } else { "lantern" }.into(), json!(true));
                if !window.with_alpha {
                    entry.insert("alpha".into(), json!(false));
                }
            }
            if window.sound_only {
                entry.insert("soundOnly".into(), json!(true));
            }
            if !window.show_cursor {
                entry.insert("cursor".into(), json!(false));
            }
            if window.kind == ShareKind::Window {
                entry.insert("titleBar".into(), json!(!window.hide_frame));
            }
            if window.frame_rate != DEFAULT_FPS as i32 {
                entry.insert("fps".into(), json!(window.frame_rate));
            }
            Value::Object(entry)
        })
        .collect();
    Value::Array(list).to_string()
}

// The file sits where other programs of the same user can write to it, so anything odd in it is skipped rather than trusted.
fn decode_shares(text: Option<&str>) -> Vec<SharedWindow> {
    let Some(Value::Array(entries)) = text.and_then(|text| serde_json::from_str::<Value>(text).ok()) else { return vec![] };
    let mut shares: Vec<SharedWindow> = Vec::new();
    for entry in entries.iter().filter_map(Value::as_object).take(MAX_SAVED_SHARES) {
        let field = |key: &str| entry.get(key).and_then(Value::as_str).map(str::to_string);
        let (Some(name), Some(title), Some(process), Some(window_class)) = (field("name"), field("title"), field("process"), field("class")) else {
            continue;
        };
        if [&name, &title, &process, &window_class].iter().any(|value| value.len() > MAX_SAVED_TEXT) || name.is_empty() {
            continue;
        }
        if shares.iter().any(|share| share.feed_name == name) {
            continue;
        }
        let flag = |key: &str| entry.get(key).and_then(Value::as_bool);
        let device = field("device");
        if device.as_ref().is_some_and(|device| device.len() > MAX_SAVED_TEXT) {
            continue;
        }
        let camera = flag("camera") == Some(true);
        let spout = !camera && flag("spout") == Some(true);
        let lantern = !camera && !spout && flag("lantern") == Some(true);
        let gpu = spout || lantern;
        let sound_only = flag("soundOnly") == Some(true) && !camera && !gpu;
        let kind = if camera {
            ShareKind::Camera
        } else if spout {
            ShareKind::Spout
        } else if lantern {
            ShareKind::Lantern
        } else if flag("display") == Some(true) {
            ShareKind::Display
        } else {
            ShareKind::Window
        };
        let fps = entry.get("fps").and_then(Value::as_i64).map(|fps| fps as i32).filter(|fps| SHARE_FRAME_RATES.contains(fps));
        let mut window = SharedWindow::new(name, title, process, window_class, (flag("audio") == Some(true) || sound_only) && !camera && !gpu, kind);
        window.sound_only = sound_only;
        window.show_cursor = flag("cursor") != Some(false);
        window.hide_frame = kind == ShareKind::Window && flag("titleBar") == Some(false);
        window.with_alpha = gpu && flag("alpha") != Some(false);
        window.frame_rate = if !camera && !sound_only { fps.unwrap_or(DEFAULT_FPS as i32) } else { DEFAULT_FPS as i32 };
        window.device = device.unwrap_or_default();
        shares.push(window);
    }
    shares
}

// last is the text both sides hold, sent or received, so a copy is never sent back to where it came from.
#[derive(Default)]
struct ClipboardSync {
    parts: HashMap<(String, u16), Assembler>,
    last: Option<String>,
    seen_change: Option<u32>,
    next_seq: u32,
}

pub struct ShareOptions {
    pub audio: bool,
    pub sound_only: bool,
    pub show_cursor: bool,
    pub hide_frame: bool,
    pub alpha: bool,
    pub frame_rate: i32,
}

#[derive(Clone)]
pub struct ActivityEntry {
    pub time: String,
    pub device: String,
    pub feed: String,
    pub started: bool,
}

pub struct Sharing {
    pub shared: Vec<SharedWindow>,
    pub paused: bool,
    pub offer_cameras: bool,
    pub problem: Option<String>,
    pub activity: Vec<ActivityEntry>,
    capture: Capture,
    save: Box<dyn FnMut(&str) + Send>,
    last_check: i64,
    checking: bool,
    checked_kinds: Vec<ShareKind>,
    watched: HashSet<(String, String)>,
    remote: RemoteInput,
    told_captured: HashMap<(String, u16), bool>,
    clipboard: ClipboardSync,
    pub feeds_changed: bool,
    pub changed: bool,
}

impl Sharing {
    pub fn new(capture: Capture, rumbles: Sender<HubInput>, saved: Option<&str>, save: impl FnMut(&str) + Send + 'static) -> Self {
        Self {
            shared: decode_shares(saved),
            paused: false,
            offer_cameras: false,
            problem: None,
            activity: Vec::new(),
            capture,
            save: Box::new(save),
            last_check: -CHECK_EVERY_MS,
            checking: false,
            checked_kinds: Vec::new(),
            watched: HashSet::new(),
            remote: RemoteInput::new(rumbles),
            told_captured: HashMap::new(),
            clipboard: ClipboardSync::default(),
            feeds_changed: false,
            changed: false,
        }
    }

    fn touched(&mut self, endpoint: &Endpoint) {
        self.changed = true;
        let now: HashSet<(String, String)> =
            self.shared.iter().flat_map(|window| window.watchers.iter().map(|watcher| (watcher.device_key.clone(), window.feed_name.clone()))).collect();
        let name = |key: &str| endpoint.book().find(key).map(|device| device.name.clone()).unwrap_or_else(|| "A device".into());
        let started: Vec<(String, String)> = now.difference(&self.watched).cloned().collect();
        let stopped: Vec<(String, String)> = self.watched.difference(&now).cloned().collect();
        for (key, feed) in started {
            self.record(name(&key), feed, true);
        }
        for (key, feed) in stopped {
            self.record(name(&key), feed, false);
        }
        self.watched = now;
        self.sync_remote(endpoint);
    }

    pub fn sync_remote(&mut self, endpoint: &Endpoint) {
        let (shared, paused) = (&self.shared, self.paused);
        self.remote.keep(|key, stream| {
            !paused && endpoint.book().find(key).is_some_and(|device| shared.iter().any(|window| window.is_watched_by(key, stream) && Self::controllable(window, device)))
        });
    }

    // Two polls in a row have to agree before the mode changes, so a brief hide does not flip it.
    pub fn poll_capture(&mut self, endpoint: &mut Endpoint) {
        let mut wanted: HashMap<(String, u16), bool> = HashMap::new();
        for window in &mut self.shared {
            let controllers: Vec<(String, u16)> = window
                .watchers
                .iter()
                .filter(|watcher| endpoint.book().find(&watcher.device_key).is_some_and(|device| Self::controllable(window, device)))
                .map(|watcher| (watcher.device_key.clone(), watcher.stream_id))
                .collect();
            if controllers.is_empty() || self.paused {
                window.cursor_captured = false;
                window.capture_votes = 0;
                continue;
            }
            let target = window.target();
            // Alt held from the other device frees a game's cursor on purpose, to click its menus, so it does not end game mode.
            let holds_alt = controllers.iter().any(|(device_key, stream_id)| self.remote.holds_alt(device_key, *stream_id));
            // A cursor Windows hid for typing from the other device must not start game mode; a game already in it keeps it.
            let typed = !window.cursor_captured && controllers.iter().any(|(device_key, stream_id)| self.remote.typed_since_move(device_key, *stream_id));
            if holds_alt || target.cursor_captured(!typed) == window.cursor_captured {
                window.capture_votes = 0;
            } else {
                window.capture_votes += 1;
                if window.capture_votes >= 2 {
                    window.cursor_captured = !window.cursor_captured;
                    window.capture_votes = 0;
                }
            }
            for key in controllers {
                wanted.insert(key, window.cursor_captured);
            }
        }
        for ((device_key, stream_id), captured) in &wanted {
            if self.told_captured.get(&(device_key.clone(), *stream_id)) != Some(captured) {
                endpoint.send_to(device_key, &Control::PointerCaptured { stream_id: *stream_id, captured: *captured });
            }
        }
        self.told_captured = wanted;
    }

    pub fn on_input(&mut self, device: &Device, input: &Input) {
        let stream_id = input.stream_id();
        let window = self.shared.iter().find(|window| window.is_watched_by(&device.public_key, stream_id) && Self::controllable(window, device));
        let Some(window) = window.filter(|_| !self.paused) else { return };
        self.remote.apply(&device.public_key, &window.target(), input);
    }

    pub fn on_clipboard(&mut self, device: &Device, stream_id: u16, seq: u32, part: u16, count: u16, data: Vec<u8>) {
        let allowed = !self.paused
            && device.clipboard
            && self.shared.iter().any(|window| window.is_watched_by(&device.public_key, stream_id) && Self::controllable(window, device));
        if !allowed {
            return;
        }
        let Some(text) = self.clipboard.parts.entry((device.public_key.clone(), stream_id)).or_default().add(seq, part, count, data) else { return };
        if self.clipboard.last.as_deref() != Some(text.as_str()) {
            crate::system::copy_text(&text);
            self.clipboard.last = Some(text);
        }
    }

    // What was on the clipboard when control began stays on the PC; only later copies are sent.
    pub fn poll_clipboard(&mut self, endpoint: &mut Endpoint) {
        let mut targets: Vec<(String, u16)> = Vec::new();
        for window in self.shared.iter().filter(|_| !self.paused) {
            for watcher in &window.watchers {
                let allowed = endpoint.book().find(&watcher.device_key).is_some_and(|device| device.clipboard && Self::controllable(window, device));
                if allowed {
                    targets.push((watcher.device_key.clone(), watcher.stream_id));
                }
            }
        }
        if targets.is_empty() {
            self.clipboard.seen_change = None;
            self.clipboard.parts.clear();
            return;
        }
        let Some(change) = crate::system::clipboard_change() else { return };
        if self.clipboard.seen_change.replace(change).is_none_or(|before| before == change) {
            return;
        }
        let Some(text) = crate::system::clipboard_text(MAX_CLIPBOARD_BYTES) else { return };
        if self.clipboard.last.as_deref() == Some(text.as_str()) {
            return;
        }
        self.clipboard.next_seq = self.clipboard.next_seq.wrapping_add(1);
        for (device_key, stream_id) in targets {
            for part in clipboard::parts(stream_id, self.clipboard.next_seq, &text).unwrap_or_default() {
                endpoint.send_to(&device_key, &part);
            }
        }
        self.clipboard.last = Some(text);
    }

    pub fn on_rumble(&mut self, device_key: &str, stream_id: u16, pad: u8, large: u8, small: u8, endpoint: &mut Endpoint) {
        if self.remote.set_rumble(device_key, stream_id, pad, large, small) {
            endpoint.send_to(device_key, &Control::Rumble { stream_id, pad, large, small });
        }
    }

    pub fn repeat_rumble(&self, endpoint: &mut Endpoint) {
        for (device_key, stream_id, pad, large, small) in self.remote.rumbles() {
            endpoint.send_to(&device_key, &Control::Rumble { stream_id, pad, large, small });
        }
    }

    pub fn pads_need_driver(&self) -> bool {
        self.remote.pads_need_driver()
    }

    pub fn controllers(&self, endpoint: &Endpoint) -> Vec<(String, String, String)> {
        let mut out: Vec<(String, String, String)> = Vec::new();
        for window in &self.shared {
            for watcher in &window.watchers {
                let Some(device) = endpoint.book().find(&watcher.device_key) else { continue };
                if Self::controllable(window, device) && !out.iter().any(|(key, _, label)| *key == device.public_key && label == window.label()) {
                    out.push((device.public_key.clone(), device.name.clone(), window.label().to_string()));
                }
            }
        }
        out
    }

    fn record(&mut self, device: String, feed: String, started: bool) {
        self.activity.insert(0, ActivityEntry { time: local_clock(), device, feed, started });
        self.activity.truncate(MAX_ACTIVITY);
    }

    fn allowed(window: &SharedWindow, device: &Device) -> bool {
        match window.kind {
            ShareKind::Camera => device.send_camera,
            ShareKind::Spout | ShareKind::Lantern => device.send_spout,
            ShareKind::Window | ShareKind::Display => device.send,
        }
    }

    fn controllable(window: &SharedWindow, device: &Device) -> bool {
        device.control && Self::allowed(window, device) && matches!(window.kind, ShareKind::Window | ShareKind::Display) && !window.sound_only
    }

    pub fn feeds_for(&self, device: &Device) -> Vec<FeedInfo> {
        self.shared
            .iter()
            .filter(|window| !self.paused && window.present() && Self::allowed(window, device))
            .map(|window| {
                if window.sound_only {
                    FeedInfo { name: window.feed_name.clone(), has_audio: true, sound_only: true, title: window.shown_title.clone(), ..Default::default() }
                } else {
                    FeedInfo {
                        name: window.feed_name.clone(),
                        width: window.width.clamp(0, u16::MAX as i32) as u16,
                        height: window.height.clamp(0, u16::MAX as i32) as u16,
                        fps: window.frame_rate as u8,
                        has_audio: window.with_audio,
                        has_alpha: window.with_alpha,
                        controllable: Self::controllable(window, device),
                        clipboard: Self::controllable(window, device) && device.clipboard,
                        title: window.shown_title.clone(),
                        ..Default::default()
                    }
                }
            })
            .collect()
    }

    // A feed that does not exist is judged as a window, so asking for it is answered the same as before.
    fn permits(&self, device: &Device, feed: &str) -> bool {
        if self.paused {
            return false;
        }
        match self.named(feed) {
            Some(index) => Self::allowed(&self.shared[index], device),
            None => device.send,
        }
    }

    pub fn enforce(&mut self, endpoint: &Endpoint) {
        let book = endpoint.book();
        self.drop_watchers(endpoint, |window, watcher| book.find(&watcher.device_key).is_some_and(|device| !Self::allowed(window, device)));
    }

    pub fn set_paused(&mut self, paused: bool, endpoint: &Endpoint) {
        if paused == self.paused {
            return;
        }
        self.paused = paused;
        if paused {
            for index in 0..self.shared.len() {
                self.shared[index].watchers.clear();
                self.stop_capture(index);
            }
        }
        self.touched(endpoint);
        self.feeds_changed = true;
    }

    pub fn set_offer_cameras(&mut self, on: bool, endpoint: &Endpoint) {
        if on == self.offer_cameras {
            return;
        }
        self.offer_cameras = on;
        if !on {
            for index in 0..self.shared.len() {
                if self.shared[index].kind == ShareKind::Camera {
                    self.lose(index, endpoint);
                }
            }
        }
        self.changed = true;
    }

    pub fn list_for_picker(&self) {
        let mut kinds = vec![ShareKind::Display, ShareKind::Spout, ShareKind::Lantern];
        if self.offer_cameras {
            kinds.push(ShareKind::Camera);
        }
        kinds.push(ShareKind::Window);
        self.capture.list(kinds, ListPurpose::Picker);
    }

    // A window that is being watched says so itself, but one that nobody watches is only noticed by asking.
    pub fn tick(&mut self, now_ms: i64, endpoint: &Endpoint) {
        if self.shared.is_empty() || self.checking || now_ms - self.last_check < CHECK_EVERY_MS {
            return;
        }
        self.last_check = now_ms;
        for index in 0..self.shared.len() {
            let window = &self.shared[index];
            if window.present() && window.kind == ShareKind::Window && !crate::system::window_alive(window.handle) {
                self.lose(index, endpoint);
            }
        }
        let mut kinds: Vec<ShareKind> = Vec::new();
        for window in &self.shared {
            if !kinds.contains(&window.kind) && (window.kind != ShareKind::Camera || self.offer_cameras) {
                kinds.push(window.kind);
            }
        }
        if kinds.is_empty() {
            return;
        }
        self.checking = true;
        self.checked_kinds = kinds.clone();
        self.capture.list(kinds, ListPurpose::Check);
    }

    pub fn on_listed(&mut self, entries: &[Shareable], endpoint: &Endpoint) {
        self.checking = false;
        let listed = std::mem::take(&mut self.checked_kinds);
        for index in 0..self.shared.len() {
            let window = &self.shared[index];
            if window.present() && window.kind != ShareKind::Window && listed.contains(&window.kind) && !entries.iter().any(|entry| entry.handle == window.handle) {
                self.lose(index, endpoint);
            }
        }
        let mut retitled = false;
        for window in self.shared.iter_mut().filter(|window| window.present() && window.kind == ShareKind::Window) {
            if let Some(entry) = entries.iter().find(|entry| entry.handle == window.handle) {
                retitled |= Self::retitle(window, entry);
            }
        }
        let mut found = false;
        let mut taken: HashSet<i64> = self.shared.iter().filter(|window| window.present()).map(|window| window.handle).collect();
        for window in self.shared.iter_mut().filter(|window| !window.present()) {
            let open: Vec<&Shareable> = entries.iter().filter(|entry| !taken.contains(&entry.handle)).collect();
            let Some(matched) = find_share(window, &open) else { continue };
            window.handle = matched.handle;
            window.device = matched.device.clone();
            window.width = matched.width;
            window.height = matched.height;
            if window.kind == ShareKind::Window {
                Self::retitle(window, matched);
            }
            taken.insert(matched.handle);
            found = true;
        }
        if retitled || found {
            self.changed = true;
            self.feeds_changed = true;
        }
    }

    // A browser changes its title with every page, so devices are told the new one while the feed keeps its name.
    fn retitle(window: &mut SharedWindow, entry: &Shareable) -> bool {
        let title = feed_label_for(entry, window.sound_only);
        if title == window.seen_title {
            return false;
        }
        window.seen_title = title.clone();
        let shown = if title == window.feed_name { String::new() } else { title };
        if shown == window.shown_title {
            return false;
        }
        window.shown_title = shown;
        true
    }

    fn lose(&mut self, index: usize, endpoint: &Endpoint) {
        if !self.shared[index].present() {
            return;
        }
        self.shared[index].watchers.clear();
        self.stop_capture(index);
        self.shared[index].handle = 0;
        self.touched(endpoint);
        self.feeds_changed = true;
    }

    pub fn share(&mut self, window: &Shareable, options: ShareOptions) {
        if self.by_handle(window.handle).is_some() {
            return;
        }
        let sound_alone = options.sound_only && !window.picture_only();
        let base = feed_label_for(window, sound_alone);
        let mut name = base.clone();
        let mut copy = 2;
        while self.named(&name).is_some() {
            name = format!("{base} ({copy})");
            copy += 1;
        }
        let mut entry = SharedWindow::new(
            name,
            window.title.clone(),
            window.process.clone(),
            window.window_class.clone(),
            (options.audio || sound_alone) && !window.picture_only(),
            window.kind,
        );
        entry.handle = window.handle;
        entry.width = window.width;
        entry.height = window.height;
        entry.sound_only = sound_alone;
        entry.show_cursor = options.show_cursor;
        entry.hide_frame = window.kind == ShareKind::Window && options.hide_frame;
        entry.with_alpha = matches!(window.kind, ShareKind::Spout | ShareKind::Lantern) && options.alpha;
        entry.frame_rate = if window.kind == ShareKind::Camera || sound_alone { DEFAULT_FPS as i32 } else { options.frame_rate };
        entry.device = window.device.clone();
        entry.seen_title = base;
        self.shared.push(entry);
        self.save_all();
        self.changed = true;
        self.feeds_changed = true;
    }

    pub fn unshare(&mut self, feed_name: &str, endpoint: &Endpoint) {
        let Some(index) = self.named(feed_name) else { return };
        self.shared[index].watchers.clear();
        self.stop_capture(index);
        self.shared.remove(index);
        self.save_all();
        self.touched(endpoint);
        self.feeds_changed = true;
    }

    pub fn on_subscribe(&mut self, device: &Device, request: &Subscribe, endpoint: &mut Endpoint) {
        let current = endpoint.book().find(&device.public_key).cloned();
        let refusal = match current {
            Some(current) if self.permits(&current, &request.feed) => self.subscribe(&device.public_key, request, endpoint),
            _ => Some(Refusal::NotShared),
        };
        if let Some(reason) = refusal {
            endpoint.send_to(&device.public_key, &Control::SubscribeRefused { stream_id: request.stream_id, reason });
        }
    }

    fn subscribe(&mut self, device_key: &str, request: &Subscribe, endpoint: &Endpoint) -> Option<Refusal> {
        let index = self.named(&request.feed).filter(|&index| !self.paused && self.shared[index].present());
        let Some(index) = index else { return Some(Refusal::NotFound) };
        let replacing = self.shared[index].is_watched_by(device_key, request.stream_id);
        let alpha = request.alpha && self.shared[index].with_alpha;
        if self.shared[index].capturing && self.shared[index].capturing_alpha != alpha {
            if self.shared[index].watchers.iter().any(|watcher| !watcher.is_stream(device_key, request.stream_id)) {
                return Some(Refusal::Busy);
            }
            self.stop_capture(index);
        }
        let all: Vec<&Watcher> = self.shared.iter().flat_map(|window| window.watchers.iter()).collect();
        if !replacing && (all.len() >= MAX_STREAMS || all.iter().filter(|watcher| watcher.device_key == device_key).count() >= MAX_STREAMS_PER_DEVICE) {
            return Some(Refusal::Busy);
        }
        let max_kbps = (request.bitrate_kbps as u32).clamp(MIN_BITRATE_KBPS, MAX_BITRATE_KBPS);
        self.remote.forget(device_key, request.stream_id);
        let window = &mut self.shared[index];
        window.watchers.retain(|watcher| !watcher.is_stream(device_key, request.stream_id));
        window.watchers.push(Watcher {
            device_key: device_key.to_string(),
            stream_id: request.stream_id,
            wants_sound: request.audio && window.with_audio,
            rate: RateControl::new(FLOOR_BITRATE_KBPS, max_kbps),
        });
        if window.capturing {
            self.capture.keyframe(window.handle);
            self.touched(endpoint);
            return None;
        }
        window.capturing = true;
        window.capturing_alpha = alpha;
        let (max_width, max_height) = if alpha { (MAX_ALPHA_WIDTH as i32, MAX_ALPHA_HEIGHT as i32) } else { (MAX_SIZE, MAX_SIZE) };
        window.stream_width = (request.width as i32).clamp(MIN_SIZE, max_width);
        window.stream_height = (request.height as i32).clamp(MIN_SIZE, max_height);
        let device = match window.kind {
            ShareKind::Camera => window.device.clone(),
            ShareKind::Spout | ShareKind::Lantern => window.title.clone(),
            _ => String::new(),
        };
        self.capture.start(StartRequest {
            handle: window.handle,
            width: window.stream_width,
            height: window.stream_height,
            bitrate_kbps: max_kbps as i32,
            audio: window.with_audio,
            picture: !window.sound_only,
            cursor: window.show_cursor,
            client_only: window.hide_frame,
            alpha,
            fps: window.frame_rate,
            device,
        });
        self.touched(endpoint);
        None
    }

    pub fn on_started(&mut self, handle: i64, ok: bool, endpoint: &mut Endpoint) {
        if ok {
            return;
        }
        let Some(index) = self.by_handle(handle) else { return };
        let window = &mut self.shared[index];
        if !window.capturing {
            return;
        }
        window.capturing = false;
        for watcher in window.watchers.drain(..) {
            endpoint.send_to(&watcher.device_key, &Control::SubscribeRefused { stream_id: watcher.stream_id, reason: Refusal::Failed });
        }
        let feed = &window.feed_name;
        self.problem = Some(match window.kind {
            ShareKind::Camera => {
                format!("Windows would not open \"{feed}\". Another app may be using it, or camera access for desktop apps is off in Windows settings.")
            }
            ShareKind::Spout => format!("Spout would not hand over \"{feed}\". The program may have stopped sending, or it draws on another graphics card."),
            ShareKind::Lantern => format!("Lantern would not hand over \"{feed}\". The program may have stopped sending, or it draws on another graphics card."),
            _ => format!("Windows would not let \"{feed}\" be captured. It may be protected, or minimized to nothing."),
        });
        self.touched(endpoint);
    }

    pub fn on_closed(&mut self, handle: i64, endpoint: &Endpoint) {
        if let Some(index) = self.by_handle(handle) {
            self.lose(index, endpoint);
        }
    }

    pub fn unsubscribe(&mut self, device_key: &str, stream_id: u16, endpoint: &Endpoint) {
        self.drop_watchers(endpoint, |_, watcher| watcher.is_stream(device_key, stream_id));
    }

    pub fn resend(&mut self, device_key: &str, stream_id: u16, frame_id: i32, indexes: &[u16], endpoint: &mut Endpoint) {
        for window in &mut self.shared {
            if !window.is_watched_by(device_key, stream_id) {
                continue;
            }
            let fragments = window.store.fragments(frame_id, indexes);
            if !fragments.is_empty() {
                endpoint.send_video(device_key, stream_id, &fragments);
            }
        }
    }

    pub fn on_report(&mut self, device_key: &str, stream_id: u16, fragments: u16, resend_requests: u16, lost_frames: u16) {
        let now = now_ns();
        for window in &mut self.shared {
            let mut lowered = false;
            for watcher in window.watchers.iter_mut().filter(|watcher| watcher.is_stream(device_key, stream_id)) {
                lowered |= watcher.rate.on_report(fragments, resend_requests, lost_frames, now).is_some();
            }
            // One encoder serves every watcher of a window, so it has to suit the one with the poorest link.
            if lowered && window.capturing {
                let kbps = window.watchers.iter().map(|watcher| watcher.rate.kbps).min().unwrap_or(FLOOR_BITRATE_KBPS);
                self.capture.bitrate(window.handle, kbps as i32);
            }
        }
    }

    // A second request while the first keyframe is still on its way would only make another one.
    pub fn request_keyframe(&mut self, device_key: &str, stream_id: u16) {
        let now = now_ns();
        for window in &mut self.shared {
            if !window.is_watched_by(device_key, stream_id) || now - window.last_keyframe_at < KEYFRAME_COALESCE_NS {
                continue;
            }
            window.last_keyframe_at = now;
            self.capture.keyframe(window.handle);
        }
    }

    pub fn drop_device(&mut self, device_key: &str, endpoint: &Endpoint) {
        self.drop_watchers(endpoint, |_, watcher| watcher.device_key == device_key);
    }

    fn drop_watchers(&mut self, endpoint: &Endpoint, gone: impl Fn(&SharedWindow, &Watcher) -> bool) {
        let mut changed = false;
        for index in 0..self.shared.len() {
            let window = &mut self.shared[index];
            let mut watchers = std::mem::take(&mut window.watchers);
            let before = watchers.len();
            watchers.retain(|watcher| !gone(window, watcher));
            let dropped = watchers.len() != before;
            window.watchers = watchers;
            if dropped && self.shared[index].watchers.is_empty() {
                self.stop_capture(index);
            }
            changed |= dropped;
        }
        if changed {
            self.touched(endpoint);
        }
    }

    pub fn drop_all(&mut self, endpoint: &Endpoint) {
        for index in 0..self.shared.len() {
            self.shared[index].watchers.clear();
            self.stop_capture(index);
        }
        self.touched(endpoint);
    }

    pub fn on_video(&mut self, handle: i64, timestamp: i64, keyframe: bool, encoded: Vec<u8>, endpoint: &mut Endpoint) {
        let Some(index) = self.by_handle(handle) else { return };
        let window = &mut self.shared[index];
        if window.watchers.is_empty() {
            return;
        }
        let id = window.next_frame;
        window.next_frame = id.wrapping_add(1);
        let fragments = video::split(&Frame { id, timestamp: ticks(timestamp), keyframe, encoded });
        for watcher in &window.watchers {
            endpoint.send_video(&watcher.device_key, watcher.stream_id, &fragments);
        }
        window.store.remember(id, fragments, now_ns());
    }

    pub fn on_audio(&mut self, handle: i64, timestamp: i64, frame: &[u8], endpoint: &mut Endpoint) {
        let Some(index) = self.by_handle(handle) else { return };
        for watcher in self.shared[index].watchers.iter().filter(|watcher| watcher.wants_sound) {
            endpoint.send_audio(&watcher.device_key, watcher.stream_id, ticks(timestamp), frame);
        }
    }

    pub fn dismiss_problem(&mut self) {
        self.problem = None;
        self.changed = true;
    }

    fn named(&self, name: &str) -> Option<usize> {
        self.shared.iter().position(|window| window.feed_name == name)
    }

    fn by_handle(&self, handle: i64) -> Option<usize> {
        self.shared.iter().position(|window| window.present() && window.handle == handle)
    }

    fn save_all(&mut self) {
        let text = encode_shares(&self.shared);
        (self.save)(&text);
    }

    fn stop_capture(&mut self, index: usize) {
        let window = &mut self.shared[index];
        if !window.capturing {
            return;
        }
        window.capturing = false;
        self.capture.stop(window.handle);
    }
}

// The capturers count in 100 ns, the wire in 90 kHz.
fn ticks(timestamp: i64) -> i32 {
    (timestamp * 9 / 1000) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lantern_share(alpha: bool) -> SharedWindow {
        let mut share = SharedWindow::new("Model".into(), "Amayadori".into(), String::new(), String::new(), false, ShareKind::Lantern);
        share.with_alpha = alpha;
        share
    }

    #[test]
    fn a_lantern_share_comes_back_as_lantern_with_its_transparency() {
        for alpha in [true, false] {
            let loaded = decode_shares(Some(&encode_shares(&[lantern_share(alpha)])));
            assert_eq!(loaded.len(), 1);
            assert_eq!(loaded[0].kind, ShareKind::Lantern);
            assert_eq!(loaded[0].title, "Amayadori");
            assert_eq!(loaded[0].with_alpha, alpha);
            assert!(!loaded[0].with_audio);
        }
    }

    #[test]
    fn a_saved_lantern_share_never_asks_for_sound() {
        let text = r#"[{"name":"Model","title":"Amayadori","process":"","class":"","audio":true,"soundOnly":true,"lantern":true}]"#;
        let loaded = decode_shares(Some(text));
        assert_eq!(loaded[0].kind, ShareKind::Lantern);
        assert!(!loaded[0].with_audio && !loaded[0].sound_only);
    }

    #[test]
    fn a_lantern_sender_is_found_again_by_its_name_only() {
        let share = lantern_share(true);
        let listed = |title: &str, kind: ShareKind| Shareable {
            handle: 1,
            title: title.into(),
            process: String::new(),
            window_class: String::new(),
            width: 0,
            height: 0,
            kind,
            primary: false,
            device: String::new(),
        };
        let spout = listed("Amayadori", ShareKind::Spout);
        let other = listed("Other", ShareKind::Lantern);
        let same = listed("Amayadori", ShareKind::Lantern);
        assert!(find_share(&share, &[&spout, &other]).is_none());
        assert_eq!(find_share(&share, &[&spout, &other, &same]).map(|entry| entry.kind), Some(ShareKind::Lantern));
    }

    #[test]
    fn lantern_senders_go_only_to_devices_allowed_gpu_senders() {
        let share = lantern_share(false);
        let allowed = Device { send_spout: true, ..Device::default() };
        let windows_only = Device { send: true, send_camera: true, ..Device::default() };
        assert!(Sharing::allowed(&share, &allowed));
        assert!(!Sharing::allowed(&share, &windows_only));
        assert!(!Sharing::controllable(&share, &Device { control: true, ..allowed }));
    }
}
