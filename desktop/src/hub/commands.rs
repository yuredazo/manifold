use super::{Command, Hub, Input, LISTEN_PORT, Pairing, Permission, PublicAddress, now_ms};
use crate::system;
use crate::watching;
use manifold_protocol::devices::Device;
use manifold_protocol::endpoint::PAIRING_WINDOW_MS;
use manifold_protocol::wire::Address;
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs};

impl Hub {
    pub(super) fn command(&mut self, command: Command) {
        match command {
            Command::Listen(on) => {
                if on {
                    self.start()
                } else {
                    self.stop()
                }
            }
            Command::OpenPairing => {
                self.start();
                if self.listening.is_none() {
                    return;
                }
                self.endpoint.open_pairing(PAIRING_WINDOW_MS);
                self.pairing_open_until = now_ms() + PAIRING_WINDOW_MS;
            }
            Command::ClosePairing => {
                self.endpoint.close_pairing();
                self.pairing_open_until = 0;
            }
            Command::Pair(text) => self.pair(&text),
            Command::ConfirmPairing(accept) => {
                self.endpoint.confirm_pairing(accept);
                self.pairing = match std::mem::replace(&mut self.pairing, Pairing::None) {
                    Pairing::CodeShown { remote_name, code, .. } if accept => Pairing::CodeShown { remote_name, code, confirmed: true },
                    _ => Pairing::None,
                };
            }
            Command::CancelPairing => {
                self.endpoint.cancel_pairing();
                self.pairing = Pairing::None;
            }
            Command::DismissPairing => self.pairing = Pairing::None,
            Command::Discover(on) => {
                if on {
                    self.discovery.listen(self.out.clone())
                } else {
                    self.discovery.stop()
                }
            }
            Command::Allow(key, permission, on) => self.update_device(&key, |device| {
                let mut device = device.clone();
                *match permission {
                    Permission::Receive => &mut device.receive,
                    Permission::Send => &mut device.send,
                    Permission::Control => &mut device.control,
                    Permission::Clipboard => &mut device.clipboard,
                    Permission::Cameras => &mut device.send_camera,
                    Permission::Senders => &mut device.send_spout,
                } = on;
                device
            }),
            Command::Unpair(key) => {
                self.sharing.drop_device(&key, &self.endpoint);
                self.watching.stop_where(&mut self.endpoint, |session| session.device_key == key);
                self.endpoint.unpair(&key);
                self.online.retain(|known| *known != key);
                self.remote_feeds.remove(&key);
            }
            Command::Watch(key, feed) => {
                let device = self.endpoint.book().find(&key).cloned();
                let info = self.remote_feeds.get(&key).and_then(|feeds| feeds.iter().find(|known| known.name == feed)).cloned();
                if let (Some(device), Some(info)) = (device, info) {
                    self.refused.entry(key).or_default().retain(|(name, _)| *name != feed);
                    self.watching.watch(&device, &info, self.settings.stream_profile, &mut self.endpoint);
                }
            }
            Command::StopWatching(key, feed) => self.watching.stop_where(&mut self.endpoint, |session| session.device_key == key && session.feed_name == feed),
            Command::ListShareable => {
                self.picker = None;
                self.sharing.list_for_picker();
            }
            Command::Share(window, options) => {
                self.sharing.share(&window, options);
                self.picker = None;
            }
            Command::Unshare(feed) => self.sharing.unshare(&feed, &self.endpoint),
            Command::MoveShare(feed, to) => self.sharing.move_share(&feed, to),
            Command::WatchHere(feed, false) => self.sharing.stop_watching_here(&feed, &self.endpoint),
            Command::WatchHere(feed, true) => {
                let view = self.sharing.own_view(&feed).filter(|_| !self.watching.previewing(&feed));
                let Some(view) = view else { return };
                let stream_id = self.watching.next_stream_id();
                let kbps = watching::request_kbps(view.width, view.height, view.alpha, view.fps, self.settings.stream_profile);
                if self.sharing.watch_here(&feed, stream_id, &view, kbps, &self.endpoint) {
                    let title = format!("{} · {}", view.label, self.endpoint.identity().name);
                    self.watching.preview(stream_id, &feed, title, view.width, view.height, view.alpha);
                }
            }
            Command::Pause(paused) => self.sharing.set_paused(paused, &self.endpoint),
            Command::DismissProblem => self.sharing.dismiss_problem(),
            Command::SetProfile(profile) => self.settings.set_stream_profile(profile),
            Command::SetOfferCameras(on) => {
                self.settings.set_offer_cameras(on);
                self.sharing.set_offer_cameras(on, &self.endpoint);
            }
            Command::SetCloseToTray(on) => self.settings.set_close_to_tray(on),
            Command::SetAutostart(on) => {
                system::set_autostart(on);
                self.autostart = system::autostart_enabled();
            }
            Command::SetHelper(helper, on) => self.switch_helper(helper, on),
            // Looked up only when asked, since it tells an outside service this computer's address.
            Command::LookUpPublic => {
                self.public_address = PublicAddress::Looking;
                let out = self.out.clone();
                std::thread::spawn(move || {
                    let found = system::https_get("api.ipify.org", "/", 64)
                        .ok()
                        .and_then(|body| String::from_utf8(body).ok())
                        .map(|text| text.trim().to_string())
                        .filter(|text| text.parse::<std::net::IpAddr>().is_ok());
                    let _ = out.send(Input::PublicAddress(found));
                });
            }
            Command::Quit => self.quit = true,
        }
    }

    fn update_device(&mut self, key: &str, change: impl FnOnce(&Device) -> Device) {
        self.endpoint.book_mut().update(key, change);
        self.devices_changed();
    }

    fn devices_changed(&mut self) {
        self.offer_to_all();
        self.sharing.enforce(&self.endpoint);
        self.sharing.sync_remote(&self.endpoint);
        let book: Vec<Device> = self.endpoint.book().devices().to_vec();
        self.watching.stop_where(&mut self.endpoint, |session| !book.iter().any(|device| device.public_key == session.device_key && device.receive));
    }

    fn pair(&mut self, text: &str) {
        let Some(address) = Address::parse(text.trim(), LISTEN_PORT) else {
            self.set_pairing(Pairing::Failed("that is not a usable address".into()));
            return;
        };
        self.start();
        if self.endpoint.is_pairing() {
            return;
        }
        self.pairing = Pairing::Connecting(address.to_string());
        if address.host.parse::<Ipv4Addr>().is_ok() {
            self.endpoint.pair(address);
            return;
        }
        let out = self.out.clone();
        std::thread::spawn(move || {
            let ip = (address.host.as_str(), address.port).to_socket_addrs().ok().and_then(|mut found| {
                found.find_map(|socket| match socket {
                    SocketAddr::V4(v4) => Some(*v4.ip()),
                    SocketAddr::V6(_) => None,
                })
            });
            let _ = out.send(Input::Resolved(address, ip));
        });
    }
}
