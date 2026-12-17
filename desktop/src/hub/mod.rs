use crate::capture::{Capture, Captured, ListPurpose, Shareable};
use crate::discovery::Discovery;
use crate::sharing::{ShareOptions, Sharing};
use crate::store::{LISTENING_KEY, Settings, Storage};
use crate::system::{self, local_addresses};
use crate::watching::Watching;
use manifold_protocol::beacon::Beacon;
use manifold_protocol::control::{Control, FeedInfo, Refusal};
use manifold_protocol::endpoint::Endpoint;
use manifold_protocol::stream::StreamProfile;
use manifold_protocol::wire::{Address, LISTEN_PORT};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, LazyLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

mod commands;
mod events;
mod helpers;
mod snapshot;

pub use helpers::{Helper, HelperState};
pub use snapshot::{DeviceView, Pairing, PublicAddress, Snapshot, WatchGroup};

const TICK_MS: i64 = 250;
// A quarter second tick is too coarse to wait a couple of frames for a missing piece.
const POLL_MS: i64 = 4;
const ADDRESSES_EVERY_TICKS: u64 = 20;
const LATENCY_EVERY_TICKS: u64 = 4;
const ANNOUNCE_EVERY_TICKS: u64 = 4;
const PUSH_EVERY: Duration = Duration::from_millis(50);
const LINK_LOG: &str = "network.log";
const SHARES_FILE: &str = "shares.json";

static START: LazyLock<Instant> = LazyLock::new(Instant::now);

pub fn now_ns() -> i64 {
    START.elapsed().as_nanos() as i64
}

pub fn now_ms() -> i64 {
    START.elapsed().as_millis() as i64
}

fn local_timestamp() -> String {
    let time = system::local_time();
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}",
        time.year, time.month, time.day, time.hour, time.minute, time.second, time.millisecond
    )
}

pub enum Input {
    Datagram(SocketAddrV4, Vec<u8>),
    Captured(Captured),
    Beacon(Beacon, String),
    PlayerClosed(u16),
    Resolved(Address, Option<Ipv4Addr>),
    PublicAddress(Option<String>),
    Command(Command),
    Rumble { device_key: String, stream_id: u16, pad: u8, large: u8, small: u8 },
    HelperChanged { helper: Helper, on: bool, done: bool },
}

pub enum Command {
    Listen(bool),
    OpenPairing,
    ClosePairing,
    Pair(String),
    ConfirmPairing(bool),
    CancelPairing,
    DismissPairing,
    Discover(bool),
    Allow(String, Permission, bool),
    Unpair(String),
    Watch(String, String),
    StopWatching(String, String),
    ListShareable,
    Share(Shareable, ShareOptions),
    Unshare(String),
    MoveShare(String, usize),
    WatchHere(String, bool),
    Pause(bool),
    DismissProblem,
    SetProfile(StreamProfile),
    SetOfferCameras(bool),
    SetCloseToTray(bool),
    SetAutostart(bool),
    SetHelper(Helper, bool),
    LookUpPublic,
    Quit,
}

#[derive(Clone, Copy)]
pub enum Permission {
    Receive,
    Send,
    Control,
    Clipboard,
    Cameras,
    Senders,
}


struct Listening {
    socket: UdpSocket,
    stop: Arc<AtomicBool>,
}

pub struct Hub {
    inputs: Receiver<Input>,
    out: Sender<Input>,
    storage: Storage,
    settings: Settings,
    endpoint: Endpoint,
    sharing: Sharing,
    watching: Watching,
    discovery: Discovery,
    listening: Option<Listening>,
    port_taken: bool,
    addresses: Vec<String>,
    resolved: HashMap<String, Ipv4Addr>,
    pairing: Pairing,
    pairing_open_until: i64,
    online: Vec<String>,
    latency: HashMap<String, i64>,
    remote_feeds: HashMap<String, Vec<FeedInfo>>,
    refused: HashMap<String, Vec<(String, Refusal)>>,
    picker: Option<Vec<Shareable>>,
    public_address: PublicAddress,
    autostart: bool,
    in_program_files: bool,
    admin_input: HelperState,
    secure_desktop: HelperState,
    ticks: u64,
    dirty: bool,
    quit: bool,
    publish: Box<dyn Fn(Snapshot) + Send>,
}

impl Hub {
    pub fn new(storage: Storage, out: Sender<Input>, inputs: Receiver<Input>, publish: impl Fn(Snapshot) + Send + 'static) -> Self {
        let settings = Settings::load(&storage);
        let identity = storage.load_identity();
        let own_id: String = identity.fingerprint().chars().take(16).collect();
        let book = storage.load_devices();
        let endpoint = Endpoint::new(identity, book, now_ms, || SystemTime::now().duration_since(UNIX_EPOCH).map(|time| time.as_millis() as i64).unwrap_or(0));
        let saver = storage.clone();
        let mut sharing = Sharing::new(Capture::new(out.clone()), out.clone(), storage.read(SHARES_FILE).as_deref(), move |text| saver.write(SHARES_FILE, text));
        sharing.offer_cameras = settings.offer_cameras;
        let admin_input = crate::admin::installed();
        if admin_input {
            crate::admin::start();
        }
        Self {
            watching: Watching::new(out.clone()),
            inputs,
            out,
            storage,
            settings,
            endpoint,
            sharing,
            discovery: Discovery::new(own_id),
            listening: None,
            port_taken: false,
            addresses: Vec::new(),
            resolved: HashMap::new(),
            pairing: Pairing::None,
            pairing_open_until: 0,
            online: Vec::new(),
            latency: HashMap::new(),
            remote_feeds: HashMap::new(),
            refused: HashMap::new(),
            picker: None,
            public_address: PublicAddress::Unknown,
            autostart: system::autostart_enabled(),
            in_program_files: system::in_program_files(),
            admin_input: HelperState::new(admin_input),
            secure_desktop: HelperState::new(crate::secure::installed()),
            ticks: 0,
            dirty: true,
            quit: false,
            publish: Box::new(publish),
        }
    }

    pub fn run(mut self) {
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
            windows::Win32::Media::timeBeginPeriod(1);
        }
        if self.storage.read(LISTENING_KEY).as_deref() == Some("on") {
            self.start();
        }
        let mut next_tick = now_ms();
        let mut next_poll = now_ms();
        let mut pushed = Instant::now() - PUSH_EVERY;
        while !self.quit {
            let now = now_ms();
            let fast = self.watching.wants_fast_poll();
            let deadline = if fast { next_tick.min(next_poll) } else { next_tick };
            match self.inputs.recv_timeout(Duration::from_millis(deadline.saturating_sub(now).max(0) as u64)) {
                Ok(input) => self.handle(input),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            while let Ok(input) = self.inputs.try_recv() {
                self.handle(input);
                if self.quit {
                    break;
                }
            }
            let now = now_ms();
            if now >= next_tick {
                next_tick = now + TICK_MS;
                self.tick();
            }
            if self.watching.wants_fast_poll() && now >= next_poll {
                next_poll = now + POLL_MS;
                let profile = self.settings.stream_profile;
                self.watching.poll(now_ns(), profile, &mut self.endpoint);
            }
            self.settle();
            if (self.dirty || self.quit) && pushed.elapsed() >= PUSH_EVERY {
                pushed = Instant::now();
                self.dirty = false;
                let snapshot = self.snapshot();
                (self.publish)(snapshot);
            }
        }
        self.stop();
        self.flush();
    }

    fn handle(&mut self, input: Input) {
        match input {
            Input::Datagram(from, bytes) => self.endpoint.on_datagram(Address::new(from.ip().to_string(), from.port()), &bytes),
            Input::Captured(captured) => self.captured(captured),
            Input::Beacon(found, host) => {
                self.discovery.hear(found, host, now_ms());
                self.dirty = true;
            }
            Input::PlayerClosed(stream_id) => match self.watching.close_preview(stream_id) {
                Some(feed) => self.sharing.stop_watching_here(&feed, &self.endpoint),
                None => self.watching.player_closed(stream_id, &mut self.endpoint),
            },
            Input::Resolved(address, ip) => match ip {
                Some(ip) => {
                    self.resolved.insert(address.host.clone(), ip);
                    if !self.endpoint.is_pairing() {
                        self.endpoint.pair(address);
                    }
                }
                None => self.set_pairing(Pairing::Failed(format!("could not find {}", address.host))),
            },
            Input::PublicAddress(found) => {
                self.public_address = found.map(|ip| PublicAddress::Found(format!("{ip}:{LISTEN_PORT}"))).unwrap_or(PublicAddress::Failed);
                self.dirty = true;
            }
            Input::Command(command) => {
                self.command(command);
                self.dirty = true;
            }
            Input::Rumble { device_key, stream_id, pad, large, small } => self.sharing.on_rumble(&device_key, stream_id, pad, large, small, &mut self.endpoint),
            Input::HelperChanged { helper, on, done } => {
                self.helper_changed(helper, on, done);
                self.dirty = true;
            }
        }
    }

    fn captured(&mut self, captured: Captured) {
        match captured {
            Captured::Video { handle, timestamp, keyframe, data } => {
                if let Some((stream_id, alpha)) = self.sharing.here_stream(handle) {
                    self.watching.preview_video(stream_id, alpha, data.clone(), keyframe);
                }
                self.sharing.on_video(handle, timestamp, keyframe, data, &mut self.endpoint)
            }
            Captured::Audio { handle, timestamp, data } => self.sharing.on_audio(handle, timestamp, &data, &mut self.endpoint),
            Captured::Closed(handle) => self.sharing.on_closed(handle, &self.endpoint),
            Captured::Started { handle, ok } => self.sharing.on_started(handle, ok, &mut self.endpoint),
            Captured::Listed { purpose: ListPurpose::Check, entries } => self.sharing.on_listed(&entries, &self.endpoint),
            Captured::Listed { purpose: ListPurpose::Picker, entries } => {
                let shared: Vec<i64> = self.sharing.shared.iter().map(|window| window.handle).collect();
                self.picker = Some(entries.into_iter().filter(|entry| !shared.contains(&entry.handle)).collect());
                self.dirty = true;
            }
        }
    }

    fn set_pairing(&mut self, pairing: Pairing) {
        self.pairing = pairing;
        self.dirty = true;
    }

    fn start(&mut self) {
        if self.listening.is_some() {
            return;
        }
        let Ok(socket) = UdpSocket::bind(("0.0.0.0", LISTEN_PORT)) else {
            self.port_taken = true;
            self.dirty = true;
            return;
        };
        self.port_taken = false;
        system::widen_receive_buffer(&socket);
        let Ok(receiver) = socket.try_clone() else { return };
        let _ = receiver.set_read_timeout(Some(Duration::from_millis(200)));
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let out = self.out.clone();
        let _ = std::thread::Builder::new().name("receive".into()).spawn(move || {
            let mut buffer = vec![0u8; 65_536];
            while !stopping.load(Ordering::Relaxed) {
                if let Ok((size, SocketAddr::V4(from))) = receiver.recv_from(&mut buffer)
                    && out.send(Input::Datagram(from, buffer[..size].to_vec())).is_err()
                {
                    break;
                }
            }
        });
        self.listening = Some(Listening { socket, stop });
        self.refresh_addresses();
        self.ticks = 0;
        self.storage.write(LISTENING_KEY, "on");
        self.dirty = true;
    }

    fn stop(&mut self) {
        if self.listening.is_none() {
            return;
        }
        self.sharing.drop_devices(&self.endpoint);
        self.watching.stop_where(&mut self.endpoint, |_| true);
        let keys: Vec<String> = self.endpoint.book().devices().iter().map(|device| device.public_key.clone()).collect();
        for key in keys {
            self.endpoint.disconnect(&key);
        }
        self.flush();
        if let Some(listening) = self.listening.take() {
            listening.stop.store(true, Ordering::Relaxed);
        }
        self.online.clear();
        self.remote_feeds.clear();
        self.pairing_open_until = 0;
        self.endpoint.close_pairing();
        self.pairing = Pairing::None;
        if !self.quit {
            self.storage.write(LISTENING_KEY, "off");
        }
        self.dirty = true;
    }

    fn tick(&mut self) {
        if self.listening.is_some() {
            self.endpoint.tick();
        }
        let now = now_ms();
        self.sharing.tick(now, &self.endpoint);
        self.sharing.poll_capture(&mut self.endpoint);
        self.sharing.repeat_rumble(&mut self.endpoint);
        self.sharing.poll_clipboard(&mut self.endpoint);
        self.watching.tick(now, self.settings.stream_profile, &mut self.endpoint);
        if self.listening.is_none() {
            return;
        }
        if self.pairing_open_until != 0 && now <= self.pairing_open_until {
            if self.ticks.is_multiple_of(ANNOUNCE_EVERY_TICKS) {
                self.discovery.announce(&self.endpoint.identity().name, LISTEN_PORT);
            }
            if self.ticks.is_multiple_of(4) {
                self.dirty = true;
            }
        }
        if self.ticks.is_multiple_of(ADDRESSES_EVERY_TICKS) {
            self.refresh_addresses();
        }
        if self.ticks.is_multiple_of(LATENCY_EVERY_TICKS) {
            self.update_latency();
        }
        self.ticks += 1;
        if self.pairing_open_until != 0 && now > self.pairing_open_until {
            self.pairing_open_until = 0;
            self.dirty = true;
        }
        if self.discovery.is_listening() && self.ticks.is_multiple_of(4) {
            self.dirty = true;
        }
    }

    fn update_latency(&mut self) {
        let latency: HashMap<String, i64> =
            self.online.iter().filter_map(|key| self.endpoint.rtt_ms(key).map(|rtt| (key.clone(), rtt.round() as i64))).collect();
        if latency != self.latency {
            self.latency = latency;
            self.dirty = true;
        }
    }

    // Listed again now and then, since a VPN such as Tailscale may come up after listening started.
    fn refresh_addresses(&mut self) {
        let addresses = own_addresses();
        if addresses != self.addresses {
            self.dirty = true;
        }
        self.endpoint.set_own_addresses(addresses.iter().filter_map(|text| Address::parse(text, LISTEN_PORT)).collect());
        self.addresses = addresses;
    }

    fn offer_feeds(&mut self, key: &str) {
        let Some(device) = self.endpoint.book().find(key).cloned() else { return };
        if !self.endpoint.is_linked(key) {
            return;
        }
        let feeds = self.sharing.feeds_for(&device);
        self.endpoint.send_to(key, &Control::FeedList(feeds));
    }

    fn offer_to_all(&mut self) {
        let keys: Vec<String> = self.endpoint.book().devices().iter().map(|device| device.public_key.clone()).collect();
        for key in keys {
            self.offer_feeds(&key);
        }
    }

    fn settle(&mut self) {
        loop {
            let events = self.endpoint.take_events();
            if events.is_empty() {
                break;
            }
            for event in events {
                self.event(event);
            }
        }
        if std::mem::take(&mut self.sharing.feeds_changed) {
            self.offer_to_all();
        }
        let sharing = &self.sharing;
        self.watching.keep_previews(|feed| sharing.is_watched_here(feed));
        self.dirty |= std::mem::take(&mut self.sharing.changed) | std::mem::take(&mut self.watching.changed);
        self.flush();
    }

    fn flush(&mut self) {
        let mut outgoing = self.endpoint.take_outgoing();
        outgoing.extend(self.endpoint.take_media());
        let Some(listening) = &self.listening else { return };
        for (to, bytes) in outgoing {
            let Some(ip) = self.resolved.get(&to.host).copied().or_else(|| to.host.parse().ok()) else { continue };
            let _ = listening.socket.send_to(&bytes, SocketAddrV4::new(ip, to.port));
        }
    }

}

fn own_addresses() -> Vec<String> {
    local_addresses().into_iter().map(|ip| format!("{ip}:{LISTEN_PORT}")).collect()
}
