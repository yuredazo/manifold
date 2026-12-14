use super::Sharing;
use manifold_protocol::clipboard::{self, Assembler};
use manifold_protocol::control::{Control, Input, MAX_CLIPBOARD_BYTES};
use manifold_protocol::devices::Device;
use manifold_protocol::endpoint::Endpoint;
use std::collections::HashMap;

// last is the text both sides hold, sent or received, so a copy is never sent back to where it came from.
#[derive(Default)]
pub(super) struct ClipboardSync {
    parts: HashMap<(String, u16), Assembler>,
    last: Option<String>,
    seen_change: Option<u32>,
    next_seq: u32,
}

impl Sharing {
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
}
