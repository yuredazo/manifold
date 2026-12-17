use iced::widget::{Space, column, container, row, text};
use manifold_protocol::stream::StreamProfile;
use manifold_protocol::wire::LISTEN_PORT;

use super::widgets::{self, Row, Weight};
use super::{Body, Message, Permission, Screen, Sheet, icons, motion, theme};
use crate::hub::{DeviceView, Snapshot};

fn listen_detail(snapshot: &Snapshot) -> String {
    if snapshot.port_taken {
        format!("Another program is using port {LISTEN_PORT}")
    } else if !snapshot.listening {
        "Off".into()
    } else if snapshot.addresses.is_empty() {
        "No network address found".into()
    } else {
        snapshot.addresses.iter().take(2).cloned().collect::<Vec<_>>().join(" · ")
    }
}

fn short_fingerprint(fingerprint: &str) -> String {
    let digits: Vec<char> = fingerprint.chars().filter(char::is_ascii_hexdigit).take(16).collect();
    digits.chunks(4).map(|group| group.iter().collect::<String>()).collect::<Vec<_>>().join(" ")
}

fn delay(profile: StreamProfile) -> (&'static str, &'static str) {
    match profile {
        StreamProfile::LowLatency => ("About 0.1 s", "Lowest"),
        StreamProfile::Balanced => ("About 0.3 s", "Balanced"),
        StreamProfile::Smooth => ("About 1 s", "Smoothest"),
    }
}

pub fn summary(device: &DeviceView) -> String {
    let mut parts = vec![if device.online { "Online".to_string() } else { "Offline".to_string() }];
    if let Some(latency) = device.latency {
        parts.push(format!("{latency} ms"));
    }
    if device.receive {
        parts.push("receiving".into());
    }
    if device.send || device.send_camera || device.send_spout {
        parts.push("sharing".into());
    }
    parts.join(" · ")
}

pub fn view(snapshot: &Snapshot) -> Body<'_> {
    let (delay_detail, profile) = delay(snapshot.profile);
    let mut page = column![
        widgets::section("This PC", true),
        Row::new(icons::WIFI, "Allow connections", listen_detail(snapshot)).trailing(motion::switch(snapshot.listening, Message::Listen)).view(),
        Row::new(icons::FINGERPRINT, "Address and fingerprint", short_fingerprint(&snapshot.fingerprint))
            .trailing(widgets::chevron())
            .on_press(Message::Open(Sheet::Address))
            .view(),
        Row::new(icons::GAUGE, "Delay when watching", delay_detail)
            .trailing(widgets::label(profile, 13.0, theme::FONT_REGULAR, theme::TEXT_SECONDARY))
            .trailing(widgets::chevron())
            .on_press(Message::Open(Sheet::Delay))
            .view(),
        widgets::section("Paired devices", false),
    ];
    if snapshot.devices.is_empty() {
        page = page.push(widgets::empty(icons::SMARTPHONE, "No paired devices", "Pair one to watch what it shares.", None));
    }
    for device in &snapshot.devices {
        page = page.push(
            Row::new(icons::SMARTPHONE, device.name.as_str(), summary(device))
                .lit(device.online)
                .trailing(widgets::chevron())
                .on_press(Message::OpenScreen(Screen::Device(device.key.clone())))
                .view(),
        );
    }
    Body::list(page.into()).pill(widgets::filled_pill(icons::PLUS, "Pair a device", Message::Open(Sheet::Pair)))
}

fn receive_detail(device: &DeviceView) -> String {
    if !device.receive {
        "Its feeds appear on Watch".into()
    } else if !device.online {
        "It is offline".into()
    } else if device.offered == 0 {
        "It shares nothing right now".into()
    } else {
        format!("Feeds on offer: {}", device.offered)
    }
}

fn switch<'a>(key: &str, permission: Permission, on: bool, enabled: bool) -> iced::Element<'a, Message> {
    let key = key.to_string();
    if enabled { motion::switch(on, move |on| Message::Allow(key.clone(), permission, on)) } else { motion::switch_disabled(on) }
}

pub fn device(device: &DeviceView) -> Body<'_> {
    let key = device.key.as_str();
    let control_detail = if device.send { "" } else { "Needs Windows and displays on" };
    let clipboard_detail = if device.control { "" } else { "Needs Control PC on" };
    let mut page = column![
        Space::new().height(4),
        Row::new(icons::DOWNLOAD, "Show its feeds here", receive_detail(device)).trailing(switch(key, Permission::Receive, device.receive, true)).view(),
        widgets::section("It can watch", false),
        Row::new(icons::MONITOR, "Windows and displays", "").trailing(switch(key, Permission::Send, device.send, true)).view(),
        Row::new(icons::POINTER, "Control PC", control_detail).dim(!device.send).trailing(switch(key, Permission::Control, device.control, device.send)).view(),
        Row::new(icons::CLIPBOARD, "Share clipboard", clipboard_detail)
            .dim(!device.control)
            .trailing(switch(key, Permission::Clipboard, device.clipboard, device.send && device.control))
            .view(),
        Row::new(icons::CAMERA, "Cameras", "").trailing(switch(key, Permission::Cameras, device.send_camera, true)).view(),
        Row::new(icons::LAYERS, "Spout and Lantern senders", "").trailing(switch(key, Permission::Senders, device.send_spout, true)).view(),
    ];
    for refused in &device.refused {
        page = page.push(container(row![widgets::icon(icons::CIRCLE_ALERT, 16.0, theme::DANGER_INK), text(refused.as_str()).size(12).style(theme::tinted(theme::DANGER_INK))].spacing(8)).padding([8, 8]));
    }
    let status = match (device.online, device.latency) {
        (true, Some(latency)) => format!("{latency} ms"),
        _ => String::new(),
    };
    page = page
        .push(widgets::section("Details", false))
        .push(Row::new(if device.online { icons::WIFI } else { icons::WIFI_OFF }, if device.online { "Online" } else { "Offline" }, status).lit(device.online).view())
        .push(Row::new(icons::FINGERPRINT, "Fingerprint", device.fingerprint.as_str()).view());
    if !device.address.is_empty() {
        page = page.push(Row::new(icons::GLOBE, "Address", device.address.as_str()).view());
    }
    let unpair = widgets::button("Unpair", Weight::Danger, Message::Open(Sheet::Unpair(device.key.clone())));
    Body::list(page.push(container(unpair).padding([16, 8])).into())
}
