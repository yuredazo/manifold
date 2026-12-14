use super::{Hub, LINK_LOG, LISTEN_PORT, Pairing, local_timestamp, own_addresses};
use manifold_protocol::control::Control;
use manifold_protocol::endpoint::Event;
use manifold_protocol::wire::Address;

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
            Event::LinkUp(device, address) => {
                let key = device.public_key;
                if !self.online.contains(&key) {
                    self.online.push(key.clone());
                }
                let at = address.to_string();
                self.endpoint.book_mut().update(&key, |known| known.reached_at(&at));
                self.offer_feeds(&key);
                // Listed again here, since a VPN such as Tailscale may have come up after listening started.
                self.addresses = own_addresses();
                let own: Vec<Address> = self.addresses.iter().filter_map(|text| Address::parse(text, LISTEN_PORT)).collect();
                self.endpoint.send_to(&key, &Control::Addresses(own));
                self.dirty = true;
            }
            Event::LinkDown(device) => {
                let key = device.public_key;
                self.redial_now = true;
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
            Event::Addresses(device, told) => {
                let told: Vec<String> = told.iter().map(Address::to_string).collect();
                self.endpoint.book_mut().update(&device.public_key, |known| known.also_at(&told));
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
            Event::ConnectFailed(_) | Event::PointerCaptured(..) | Event::Rumble { .. } | Event::SenderStats { .. } => {}
            Event::Clipboard { device, stream_id, seq, part, count, data } => self.sharing.on_clipboard(&device, stream_id, seq, part, count, data),
            Event::Nack { device, stream_id, frame_id, indexes } => self.sharing.resend(&device.public_key, stream_id, frame_id, &indexes, &mut self.endpoint),
            Event::StreamReport { device, stream_id, fragments, resend_requests, lost_frames, .. } => {
                self.sharing.on_report(&device.public_key, stream_id, fragments, resend_requests, lost_frames)
            }
            Event::Video(device, stream_id, fragment) => self.watching.on_video(&device, stream_id, &fragment),
            Event::Audio(device, stream_id, _, frame) => self.watching.on_audio(&device, stream_id, frame),
            Event::Log(message) => self.storage.append(LINK_LOG, &format!("{} {message}", local_timestamp())),
        }
    }
}
