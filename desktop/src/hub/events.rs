use super::{Hub, LINK_LOG, Pairing, local_timestamp};
use manifold_protocol::endpoint::Event;

impl Hub {
    pub(super) fn event(&mut self, event: Event) {
        match event {
            Event::PairingCode { remote_name, code, .. } => self.set_pairing(Pairing::CodeShown { remote_name, code, confirmed: false }),
            Event::Paired(_) => {
                self.pairing = Pairing::None;
                self.pairing_open_until = 0;
                self.endpoint.close_pairing();
                self.dirty = true;
            }
            Event::PairingFailed(reason) => self.set_pairing(Pairing::Failed(reason)),
            Event::LinkUp(device, _) => {
                let key = device.public_key;
                if !self.online.contains(&key) {
                    self.online.push(key.clone());
                }
                self.offer_feeds(&key);
                self.dirty = true;
            }
            Event::LinkDown(device) => {
                let key = device.public_key;
                self.online.retain(|known| *known != key);
                self.remote_feeds.remove(&key);
                self.refused.remove(&key);
                self.sharing.drop_device(&key, &self.endpoint);
                self.watching.stop_where(&mut self.endpoint, |session| session.device_key == key);
                self.dirty = true;
            }
            Event::LinkResumed(device) => self.watching.on_link_resumed(&device),
            Event::Feeds(device, feeds) => {
                self.refused.remove(&device.public_key);
                self.watching.on_feeds(&device, &feeds, &mut self.endpoint);
                self.remote_feeds.insert(device.public_key, feeds);
                self.dirty = true;
            }
            Event::Subscribe(device, request) => self.sharing.on_subscribe(&device, &request, &mut self.endpoint),
            Event::SubscribeRefused { device, stream_id, reason } => {
                if let Some(session) = self.watching.sessions.iter().find(|session| session.stream_id == stream_id && session.device_key == device.public_key) {
                    let feed = session.feed_name.clone();
                    let list = self.refused.entry(device.public_key.clone()).or_default();
                    list.retain(|(name, _)| *name != feed);
                    list.push((feed, reason));
                    self.watching.stop(stream_id, &mut self.endpoint);
                    self.dirty = true;
                }
            }
            Event::Unsubscribe(device, stream_id) => self.sharing.unsubscribe(&device.public_key, stream_id, &self.endpoint),
            Event::KeyframeRequest(device, stream_id) => self.sharing.request_keyframe(&device.public_key, stream_id),
            Event::Input(device, input) => {
                let missing = self.sharing.pads_need_driver();
                self.sharing.on_input(&device, &input);
                self.dirty |= missing != self.sharing.pads_need_driver();
            }
            Event::PointerCaptured(..) | Event::Rumble { .. } | Event::SenderStats { .. } => {}
            Event::Clipboard { device, stream_id, seq, part, count, data } => self.sharing.on_clipboard(&device, stream_id, seq, part, count, data),
            Event::Nack { device, stream_id, frame_id, indexes } => self.sharing.resend(&device.public_key, stream_id, frame_id, &indexes, &mut self.endpoint),
            Event::StreamReport { device, stream_id, fragments, resend_requests, lost_frames, .. } => {
                self.sharing.on_report(&device.public_key, stream_id, fragments, resend_requests, lost_frames)
            }
            Event::Video(device, stream_id, fragment) => self.watching.on_video(&device, stream_id, &fragment),
            Event::Audio(device, stream_id, timestamp, frame) => self.watching.on_audio(&device, stream_id, timestamp, frame),
            Event::Log(message) => self.storage.append(LINK_LOG, &format!("{} {message}", local_timestamp())),
        }
    }
}
