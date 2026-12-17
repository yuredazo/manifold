use iced::widget::{Space, column, container, mouse_area, row, text, text_input};
use iced::{Alignment, Element, Length, Padding, alignment};
use manifold_protocol::stream::StreamProfile;

use super::widgets::{self, Weight, button, line};
use super::{Message, Sheet, icons, motion, theme};
use crate::hub::{DeviceView, Pairing, PublicAddress, Snapshot};

pub const ADDRESS_FIELD: &str = "pair-address";

fn panel<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let panel = container(theme::clean_scroll(content)).padding(Padding { top: 14.0, right: 10.0, bottom: 10.0, left: 10.0 }).width(Length::Fill).style(theme::modal);
    container(panel).padding(6).width(Length::Fill).height(Length::Fill).align_y(alignment::Vertical::Bottom).into()
}

fn header<'a>(title: String, back: Option<Message>) -> Element<'a, Message> {
    let mut top = row![].spacing(4).align_y(Alignment::Center);
    if let Some(back) = back {
        top = top.push(widgets::icon_button(icons::ARROW_LEFT, back));
    }
    let top = top.push(line(title, 16.0, theme::FONT_SEMIBOLD, theme::ZINC_50));
    container(top).padding(Padding { top: 0.0, right: 6.0, bottom: 10.0, left: 6.0 }).into()
}

fn label<'a>(title: &'a str, first: bool) -> Element<'a, Message> {
    container(widgets::label(title, 13.0, theme::FONT_MEDIUM, theme::TEXT_SECONDARY)).padding(Padding { top: if first { 0.0 } else { 12.0 }, right: 12.0, bottom: 6.0, left: 12.0 }).into()
}

struct Item<'a> {
    glyph: &'static [u8],
    title: String,
    detail: Option<String>,
    trailing: Vec<Element<'a, Message>>,
    on_press: Option<Message>,
    chosen: bool,
}

impl<'a> Item<'a> {
    fn new(glyph: &'static [u8], title: impl Into<String>) -> Self {
        Self { glyph, title: title.into(), detail: None, trailing: Vec::new(), on_press: None, chosen: false }
    }

    fn detail(mut self, detail: impl Into<String>) -> Self {
        self.detail = Some(detail.into());
        self
    }

    fn trailing(mut self, element: impl Into<Element<'a, Message>>) -> Self {
        self.trailing.push(element.into());
        self
    }

    fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }

    fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = chosen;
        self
    }

    fn view(self) -> Element<'a, Message> {
        let (ink, secondary) = (theme::ZINC_50, theme::TEXT_SECONDARY);
        let mut lines = column![line(self.title, 14.0, theme::FONT_REGULAR, ink)].width(Length::Fill);
        if let Some(detail) = self.detail {
            lines = lines.push(line(detail, 13.0, theme::FONT_REGULAR, secondary));
        }
        let mut content = row![Space::new().height(32), widgets::icon(self.glyph, 20.0, ink), lines].spacing(12).align_y(Alignment::Center);
        for element in self.trailing {
            content = content.push(element);
        }
        let body = container(content).padding(Padding { top: 6.0, right: 12.0, bottom: 6.0, left: 0.0 }).width(Length::Fill);
        let (rest, hover) = if self.chosen { (theme::CHOSEN, theme::CHOSEN_HOVER) } else { (theme::OPTION, theme::OPTION_HOVER) };
        let hover = if self.on_press.is_some() { hover } else { rest };
        let surface = motion::hover_surface(body, rest, hover);
        match self.on_press {
            Some(message) => mouse_area(surface).on_press(message).interaction(iced::mouse::Interaction::Pointer).into(),
            None => surface,
        }
    }
}

fn small_button<'a>(title: &'a str, on_press: Option<Message>) -> Element<'a, Message> {
    let ink = if on_press.is_some() { theme::ZINC_50 } else { theme::TEXT_DISABLED };
    let face = container(widgets::label(title, 13.0, theme::FONT_MEDIUM, ink)).padding([0, 12]).center_y(32);
    // Its own ink, or a chosen row's dark ink would reach the label.
    let (rest, hover) = (theme::Look { ink: Some(ink), ..theme::SMALL }, theme::Look { ink: Some(ink), ..theme::SMALL_HOVER });
    match on_press {
        Some(message) => mouse_area(motion::hover_surface(face, rest, hover)).on_press(message).interaction(iced::mouse::Interaction::Pointer).into(),
        None => motion::hover_surface(face, rest, rest),
    }
}

fn gap<'a>(height: f32) -> Element<'a, Message> {
    Space::new().height(height).into()
}

fn pairing_left(snapshot: &Snapshot) -> Option<String> {
    (snapshot.pairing_left_ms > 0).then(|| {
        let seconds = snapshot.pairing_left_ms / 1000;
        format!("{}:{:02}", seconds / 60, seconds % 60)
    })
}

fn pair<'a>(snapshot: &'a Snapshot) -> Element<'a, Message> {
    let list = column![header("Pair a device".into(), None), label("Nearby", true)].spacing(0);
    let mut nearby = column![].spacing(8);
    if snapshot.nearby.is_empty() {
        nearby = nearby.push(Item::new(icons::WIFI, "Looking for devices").detail("Devices open to pairing appear here.").view());
    }
    for found in &snapshot.nearby {
        let detail = format!("{} · {}", found.host, manifold_protocol::crypto::readable_fingerprint(&found.id));
        nearby = nearby.push(
            Item::new(icons::MONITOR_SMARTPHONE, found.name.as_str())
                .detail(detail)
                .trailing(widgets::chevron())
                .on_press(Message::PairWith(format!("{}:{}", found.host, found.port)))
                .view(),
        );
    }
    let open = match pairing_left(snapshot) {
        Some(left) => Item::new(icons::WIFI, format!("Pairing open, {left} left"))
            .detail("Nearby devices can see this PC")
            .trailing(small_button("Close", Some(Message::ClosePairing)))
            .chosen(true),
        None => Item::new(icons::WIFI, "Let another device pair").detail("Then type this PC's address on it.").on_press(Message::OpenPairing),
    };
    let ways = column![
        Item::new(icons::KEYBOARD, "Enter its address").detail("Type the other device's address.").trailing(widgets::chevron()).on_press(Message::Open(Sheet::PairAddress)).view(),
        open.view(),
    ]
    .spacing(8);
    panel(list.push(motion::grow(nearby)).push(gap(12.0)).push(ways))
}

fn pair_address<'a>(typed: &'a str) -> Element<'a, Message> {
    let help = container(text("On the other device, turn on Allow connections, then pick Let another device pair.").size(13).style(theme::tinted(theme::TEXT_SECONDARY)))
        .padding(Padding { top: 0.0, right: 6.0, bottom: 16.0, left: 6.0 });
    let field = text_input("192.168.1.20", typed)
        .id(ADDRESS_FIELD)
        .on_input(Message::Typed)
        .on_submit(Message::PairWith(typed.to_string()))
        .size(14)
        .padding(Padding { top: 12.0, right: 16.0, bottom: 12.0, left: 16.0 })
        .style(theme::field);
    let content = column![
        header("Pair a device".into(), Some(Message::Open(Sheet::Pair))),
        help,
        container(widgets::label("Address of the other device", 13.0, theme::FONT_MEDIUM, theme::TEXT_SECONDARY)).padding(Padding { top: 0.0, right: 6.0, bottom: 6.0, left: 6.0 }),
        field,
        gap(16.0),
        button("Pair", Weight::Filled, Message::PairWith(typed.to_string())),
    ];
    panel(content)
}

fn address(snapshot: &Snapshot) -> Element<'_, Message> {
    let fingerprint = container(
        row![
            widgets::icon(icons::FINGERPRINT, 20.0, theme::ZINC_50),
            column![widgets::label("Fingerprint", 14.0, theme::FONT_REGULAR, theme::ZINC_50), text(snapshot.fingerprint.as_str()).size(13).style(theme::tinted(theme::TEXT_SECONDARY))].width(Length::Fill),
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding(Padding { top: 8.0, right: 12.0, bottom: 8.0, left: 12.0 })
    .width(Length::Fill)
    .style(theme::fill(theme::ZINC_800, 24.0));
    let mut addresses = column![].spacing(8);
    if !snapshot.listening {
        addresses = addresses.push(Item::new(icons::WIFI_OFF, "Turn on Allow connections to get an address.").view());
    } else {
        for found in &snapshot.addresses {
            addresses = addresses.push(Item::new(icons::WIFI, "Local").detail(found.as_str()).trailing(widgets::window_button(icons::COPY, theme::SMALL_GHOST, theme::SMALL_HOVER, Message::Copy(found.clone()))).view());
        }
        let public = match &snapshot.public_address {
            PublicAddress::Unknown => Item::new(icons::GLOBE, "Public").detail("Only looked up when you ask").trailing(small_button("Look up", Some(Message::LookUpPublic))),
            PublicAddress::Looking => Item::new(icons::GLOBE, "Public").detail("Asking api.ipify.org").trailing(small_button("Looking", None)),
            PublicAddress::Failed => Item::new(icons::GLOBE, "Public").detail("Could not find it").trailing(small_button("Try again", Some(Message::LookUpPublic))),
            PublicAddress::Found(found) => Item::new(icons::GLOBE, "Public").detail(found.as_str()).trailing(widgets::window_button(icons::COPY, theme::SMALL_GHOST, theme::SMALL_HOVER, Message::Copy(found.clone()))),
        };
        addresses = addresses.push(public.view());
    }
    panel(column![header("Address and fingerprint".into(), None), fingerprint, label("Addresses", false), addresses])
}

fn delay(snapshot: &Snapshot) -> Element<'_, Message> {
    let choices = [
        (StreamProfile::LowLatency, "Lowest delay", "About 0.1 s, may stutter on weak Wi-Fi."),
        (StreamProfile::Balanced, "Balanced", "About 0.3 s, steady."),
        (StreamProfile::Smooth, "Smoothest", "About 1 s, fewest stutters."),
    ];
    let options = choices.into_iter().map(|(profile, title, detail)| {
        let glyph = if profile == snapshot.profile { icons::CHECK } else { icons::GAUGE };
        Item::new(glyph, title).detail(detail).chosen(profile == snapshot.profile).on_press(Message::SetProfile(profile)).view()
    });
    panel(column![header("Delay when watching".into(), None), column(options).spacing(8)])
}

fn unpair(device: &DeviceView) -> Element<'_, Message> {
    let words = column![
        text(format!("Unpair {}?", device.name)).size(16).font(theme::FONT_SEMIBOLD).style(theme::tinted(theme::ZINC_50)).center(),
        text("You need to pair it again to connect.").size(13).style(theme::tinted(theme::TEXT_SECONDARY)).center(),
    ]
    .spacing(4)
    .width(Length::Fill)
    .align_x(Alignment::Center);
    let buttons = row![button("Cancel", Weight::Quiet, Message::CloseSheet), button("Unpair", Weight::Danger, Message::Unpair(device.key.clone()))].spacing(8);
    panel(column![container(words).padding(Padding { top: 12.0, right: 6.0, bottom: 20.0, left: 6.0 }), buttons])
}

pub fn sheet<'a>(sheet: &Sheet, snapshot: &'a Snapshot, typed: &'a str, find: impl Fn(&str) -> Option<&'a DeviceView>) -> Option<Element<'a, Message>> {
    Some(match sheet {
        Sheet::Pair => pair(snapshot),
        Sheet::PairAddress => pair_address(typed),
        Sheet::Address => address(snapshot),
        Sheet::Delay => delay(snapshot),
        Sheet::Unpair(key) => unpair(find(key)?),
    })
}

fn code(code: &str) -> String {
    if code.len() == 6 { format!("{} {}", &code[..3], &code[3..]) } else { code.to_string() }
}

pub fn pairing(pairing: &Pairing) -> (Element<'_, Message>, Option<Message>) {
    let (title, body, shown, buttons, dismiss): (String, String, Option<String>, Element<'_, Message>, Option<Message>) = match pairing {
        Pairing::None => return (Space::new().into(), None),
        Pairing::Connecting(address) => ("Pair a device".into(), format!("Connecting to {address}"), None, button("Cancel", Weight::Quiet, Message::CancelPairing), None),
        Pairing::CodeShown { remote_name, code: digits, confirmed: false } => (
            format!("Pair with {remote_name}?"),
            "Check that both screens show this code.".into(),
            Some(code(digits)),
            row![button("They do not match", Weight::Quiet, Message::ConfirmPairing(false)), button("They match", Weight::Filled, Message::ConfirmPairing(true))].spacing(8).into(),
            None,
        ),
        Pairing::CodeShown { remote_name, code: digits, confirmed: true } => (
            format!("Pair with {remote_name}?"),
            format!("Waiting for {remote_name} to confirm."),
            Some(code(digits)),
            button("Cancel", Weight::Quiet, Message::CancelPairing),
            None,
        ),
        Pairing::Failed(reason) => ("Pairing failed".into(), format!("Reason: {reason}."), None, button("OK", Weight::Filled, Message::DismissPairing), Some(Message::DismissPairing)),
    };
    let mut words = column![
        text(title).size(16).font(theme::FONT_SEMIBOLD).style(theme::tinted(theme::ZINC_50)).center(),
        text(body).size(13).style(theme::tinted(theme::TEXT_SECONDARY)).center(),
    ]
    .spacing(4)
    .width(Length::Fill)
    .align_x(Alignment::Center);
    if let Some(shown) = shown {
        words = words.push(container(widgets::label(shown, 32.0, theme::FONT_SEMIBOLD, theme::ZINC_50)).padding(Padding { top: 16.0, right: 0.0, bottom: 4.0, left: 0.0 }));
    }
    (panel(column![container(words).padding(Padding { top: 12.0, right: 6.0, bottom: 20.0, left: 6.0 }), buttons]), dismiss)
}
