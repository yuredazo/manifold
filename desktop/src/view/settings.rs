use iced::widget::text::Wrapping;
use iced::widget::{Space, column, container, mouse_area, row, text};
use iced::{Alignment, Element, Length, Padding};

use super::widgets::{self, line};
use super::{Body, Message, Screen, icons, motion, theme};
use crate::hub::Snapshot;

const SOURCE: &str = "https://github.com/yuredazo/manifold";
const SECURITY: &str = "https://github.com/yuredazo/manifold/blob/main/SECURITY.md";
const PRIVACY: &str = include_str!("../../../PRIVACY.md");
const CHANGELOG: &str = include_str!("../../../CHANGELOG.md");

#[derive(Clone, Copy)]
pub enum Setting {
    Autostart,
    Tray,
    AdminInput,
    SecureDesktop,
    Cameras,
}

struct Credit {
    name: &'static str,
    detail: &'static str,
    url: &'static str,
}

const CREDITS: &[Credit] = &[
    Credit { name: "iced", detail: "Interface · MIT", url: "https://github.com/iced-rs/iced" },
    Credit { name: "Outfit", detail: "Typeface · SIL OFL 1.1", url: "https://github.com/Outfitio/Outfit-Fonts" },
    Credit { name: "Lucide", detail: "Icons · ISC", url: "https://lucide.dev" },
    Credit { name: "Spout", detail: "Spout senders · BSD 2-Clause, Lynn Jarvis", url: "https://spout.zeal.co" },
    Credit { name: "snow", detail: "Noise handshakes · Apache 2.0 or MIT", url: "https://github.com/mcginty/snow" },
    Credit { name: "RustCrypto", detail: "Encryption · Apache 2.0 or MIT", url: "https://github.com/RustCrypto" },
    Credit { name: "dalek-cryptography", detail: "X25519 keys · BSD 3-Clause", url: "https://github.com/dalek-cryptography/curve25519-dalek" },
    Credit { name: "windows-rs", detail: "Windows APIs · MIT or Apache 2.0", url: "https://github.com/microsoft/windows-rs" },
    Credit { name: "winit", detail: "Windows and input · Apache 2.0", url: "https://github.com/rust-windowing/winit" },
];

pub fn notices_file() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.join("licenses").join("THIRD-PARTY-NOTICES.txt")).filter(|path| path.is_file())
}

fn group<'a>(title: &'a str, rows: Vec<Element<'a, Message>>) -> Element<'a, Message> {
    let mut panel = column![];
    for (index, item) in rows.into_iter().enumerate() {
        if index > 0 {
            panel = panel.push(container(container(Space::new().height(1)).width(Length::Fill).style(theme::fill(theme::EDGE, 0.0))).padding([0, 8]));
        }
        panel = panel.push(item);
    }
    let label = container(widgets::label(title, 12.0, theme::FONT_MEDIUM, theme::TEXT_SECONDARY)).padding(Padding { top: 0.0, right: 4.0, bottom: 6.0, left: 4.0 });
    column![label, container(panel).padding(4).width(Length::Fill).style(theme::panel)].into()
}

fn item<'a>(glyph: &'static [u8], title: &'a str, detail: Option<&'a str>, trailing: Element<'a, Message>, ink: iced::Color) -> Element<'a, Message> {
    let mut lines = column![line(title, 14.0, theme::FONT_REGULAR, ink)].width(Length::Fill);
    // A row that can have a second line is as tall without one, so it does not jump when its switch turns on.
    let height = if detail.is_some() { 36 } else { 32 };
    if let Some(detail) = detail.filter(|detail| !detail.is_empty()) {
        lines = lines.push(text(detail).size(13).style(theme::tinted(theme::TEXT_SECONDARY)));
    }
    let content = row![Space::new().height(height), widgets::icon(glyph, 18.0, ink), lines, trailing].spacing(10).align_y(Alignment::Center);
    container(content).padding(Padding { top: 6.0, right: 8.0, bottom: 6.0, left: 0.0 }).width(Length::Fill).into()
}

fn toggle<'a>(glyph: &'static [u8], title: &'a str, detail: Option<&'a str>, on: bool, setting: Setting, enabled: bool) -> Element<'a, Message> {
    let switch = if enabled { motion::switch(on, move |on| Message::Set(setting, on)) } else { motion::switch_disabled(on) };
    item(glyph, title, detail, switch, if enabled { theme::ZINC_50 } else { theme::TEXT_DISABLED })
}

fn link<'a>(glyph: &'static [u8], title: &'a str, trailing: &'static [u8], on_press: Message) -> Element<'a, Message> {
    let face = item(glyph, title, None, widgets::icon(trailing, 18.0, theme::TEXT_SECONDARY), theme::ZINC_50);
    mouse_area(motion::hover_surface(face, theme::LINK, theme::LINK_HOVER)).on_press(on_press).interaction(iced::mouse::Interaction::Pointer).into()
}

const NEEDS_PROGRAM_FILES: &str = "Needs Manifold in Program Files";

fn admin_detail(snapshot: &Snapshot) -> &'static str {
    if !snapshot.in_program_files {
        return NEEDS_PROGRAM_FILES;
    }
    let helper = snapshot.admin_input;
    match (helper.busy, helper.failed) {
        (true, _) => "Waiting for Windows",
        (false, Some(true)) => "Could not set up the helper",
        (false, Some(false)) => "Could not remove the helper",
        (false, None) if helper.on => "Programs you run could control them too",
        (false, None) => "",
    }
}

fn secure_detail(snapshot: &Snapshot) -> &'static str {
    if !snapshot.in_program_files {
        return NEEDS_PROGRAM_FILES;
    }
    let helper = snapshot.secure_desktop;
    match (helper.busy, helper.failed, snapshot.secure_outdated) {
        (true, _, _) => "Waiting for Windows",
        (false, Some(true), _) => "Could not install the service",
        (false, Some(false), _) => "Could not remove the service",
        (false, None, true) => "Switch off and on to update the service",
        (false, None, false) if helper.on => "Devices you allow can answer them",
        (false, None, false) => "",
    }
}

pub fn view(snapshot: &Snapshot) -> Body<'_> {
    let mark = widgets::icon(icons::MARK, 40.0, theme::ZINC_50);
    let about = row![
        mark,
        column![
            widgets::label("Manifold", 15.0, theme::FONT_SEMIBOLD, theme::ZINC_50),
            widgets::label(concat!("Version ", env!("CARGO_PKG_VERSION")), 13.0, theme::FONT_REGULAR, theme::TEXT_SECONDARY),
        ],
    ]
    .spacing(12)
    .align_y(Alignment::Center);
    let window = group(
        "Window",
        vec![
            toggle(icons::POWER, "Start with Windows", None, snapshot.autostart, Setting::Autostart, true),
            toggle(icons::PANEL_BOTTOM, "Keep running in the tray", None, snapshot.close_to_tray, Setting::Tray, true),
            toggle(icons::SHIELD, "Control programs run as administrator", Some(admin_detail(snapshot)), snapshot.admin_input.on, Setting::AdminInput, snapshot.in_program_files && !snapshot.admin_input.busy),
            toggle(icons::LOCK, "Show UAC prompts and lock screen", Some(secure_detail(snapshot)), snapshot.secure_desktop.on, Setting::SecureDesktop, snapshot.in_program_files && !snapshot.secure_desktop.busy),
        ],
    );
    let sharing = group("Sharing", vec![toggle(icons::CAMERA, "Offer cameras", None, snapshot.offer_cameras, Setting::Cameras, true)]);
    let project = group(
        "Project",
        vec![
            link(icons::CODE, "Source code", icons::EXTERNAL_LINK, Message::OpenUrl(SOURCE)),
            link(icons::BUG, "Report a vulnerability", icons::EXTERNAL_LINK, Message::OpenUrl(SECURITY)),
            link(icons::HISTORY, "Changelog", icons::CHEVRON_RIGHT, Message::OpenScreen(Screen::Changelog)),
            link(icons::FILE_TEXT, "Acknowledgements", icons::CHEVRON_RIGHT, Message::OpenScreen(Screen::Acknowledgements)),
            link(icons::SHIELD, "Privacy Policy", icons::CHEVRON_RIGHT, Message::OpenScreen(Screen::Privacy)),
        ],
    );
    let page = column![container(about).padding(Padding { top: 4.0, right: 8.0, bottom: 16.0, left: 8.0 }), column![window, sharing, project].spacing(14)];
    Body::list(container(page).padding([0, 8]).into())
}

pub fn acknowledgements<'a>() -> Body<'a> {
    let mut rows: Vec<Element<'a, Message>> = CREDITS.iter().map(|credit| link_with(credit.name, credit.detail, Message::OpenUrl(credit.url))).collect();
    if notices_file().is_some() {
        rows.push(link_with("Every licence", "The full text for each library", Message::OpenNotices));
    }
    let list = group("Built on", rows);
    Body::list(container(list).padding(Padding { top: 4.0, right: 8.0, bottom: 0.0, left: 8.0 }).into())
}

pub fn privacy<'a>() -> Body<'a> {
    let paragraph = |words: &'a str| text(words).size(13).style(theme::tinted(theme::TEXT_SECONDARY)).wrapping(Wrapping::WordOrGlyph).width(Length::Fill);
    let mut page = column![].spacing(10);
    for words in PRIVACY.lines().map(str::trim).filter(|words| !words.is_empty()) {
        page = if let Some(heading) = words.strip_prefix("## ") {
            let title = text(heading).size(14).font(theme::FONT_MEDIUM).style(theme::tinted(theme::ZINC_50));
            page.push(container(title).padding(Padding { top: 8.0, ..Padding::ZERO }))
        } else {
            page.push(paragraph(words.strip_prefix("- ").unwrap_or(words)))
        };
    }
    Body::list(container(page).padding(Padding { top: 4.0, right: 16.0, bottom: 16.0, left: 16.0 }).into())
}

fn versions(markdown: &str) -> Vec<(&str, Vec<&str>)> {
    let mut versions: Vec<(&str, Vec<&str>)> = Vec::new();
    for line in markdown.lines() {
        if let Some(version) = line.strip_prefix("## ") {
            versions.push((version.trim(), Vec::new()));
        } else if let (Some(entry), Some((_, lines))) = (line.strip_prefix("- "), versions.last_mut()) {
            lines.push(entry.trim());
        }
    }
    versions
}

pub fn changelog<'a>() -> Body<'a> {
    let mut page = column![].spacing(20);
    for (version, lines) in versions(CHANGELOG) {
        let title = text(version).size(14).font(theme::FONT_MEDIUM).style(theme::tinted(theme::ZINC_50));
        let entries = lines.into_iter().map(|words| text(words).size(13).style(theme::tinted(theme::TEXT_SECONDARY)).wrapping(Wrapping::WordOrGlyph).width(Length::Fill).into());
        page = page.push(column![title, column(entries).spacing(8)].spacing(8));
    }
    Body::list(container(page).padding(Padding { top: 4.0, right: 16.0, bottom: 16.0, left: 16.0 }).into())
}

fn link_with<'a>(title: &'a str, detail: &'a str, on_press: Message) -> Element<'a, Message> {
    let face = item(icons::CODE, title, Some(detail), widgets::icon(icons::EXTERNAL_LINK, 18.0, theme::TEXT_SECONDARY), theme::ZINC_50);
    mouse_area(motion::hover_surface(face, theme::LINK, theme::LINK_HOVER)).on_press(on_press).interaction(iced::mouse::Interaction::Pointer).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_changelog_entry_is_this_version() {
        let versions = versions(CHANGELOG);
        assert_eq!(versions.first().map(|(version, _)| *version), Some(env!("CARGO_PKG_VERSION")));
        assert!(versions.iter().all(|(_, lines)| !lines.is_empty()));
    }

    #[test]
    fn changelog_lines_belong_to_the_version_above_them() {
        let parsed = versions("# Changelog\n\n## 0.2.0\n\n- Two\n- Three\n\n## 0.1.0\n\n- One\n");
        assert_eq!(parsed, vec![("0.2.0", vec!["Two", "Three"]), ("0.1.0", vec!["One"])]);
    }
}
