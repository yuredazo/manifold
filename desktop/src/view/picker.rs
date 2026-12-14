use iced::widget::{Space, column, container, mouse_area, row};
use iced::{Alignment, Element, Length, Padding};

use super::share::glyph;
use super::widgets::{self, Row, line};
use super::{Body, Message, icons, motion, theme};
use crate::capture::{ShareKind, Shareable};
use crate::hub::Snapshot;
use crate::sharing::{SHARE_FRAME_RATES, ShareOptions, Sound};
use manifold_protocol::control::DEFAULT_FPS;


#[derive(Clone, Copy)]
pub enum Choice {
    Picture,
    Sound,
    HideFrame,
    Pointer,
    Transparency,
}

pub struct Choices {
    picture: bool,
    sound: bool,
    hide_frame: bool,
    pointer: bool,
    transparency: bool,
    frame_rate: i32,
}

impl Default for Choices {
    fn default() -> Self {
        Self { picture: true, sound: true, hide_frame: true, pointer: true, transparency: true, frame_rate: DEFAULT_FPS as i32 }
    }
}

impl Choices {
    pub fn set(&mut self, choice: Choice, on: bool) {
        match choice {
            Choice::Picture => self.picture = on,
            Choice::Sound => self.sound = on,
            Choice::HideFrame => self.hide_frame = on,
            Choice::Pointer => self.pointer = on,
            Choice::Transparency => self.transparency = on,
        }
    }

    pub fn set_frame_rate(&mut self, rate: i32) {
        self.frame_rate = rate;
    }

    fn applies(&self, choice: Choice, kind: Option<ShareKind>) -> bool {
        let picture_only = matches!(kind, Some(ShareKind::Camera | ShareKind::Spout | ShareKind::Lantern));
        let is = |kinds: &[ShareKind]| kind.is_none_or(|kind| kinds.contains(&kind));
        match choice {
            Choice::Picture => !picture_only,
            Choice::Sound => self.picture && !picture_only,
            Choice::HideFrame => self.picture && is(&[ShareKind::Window]),
            Choice::Pointer => self.picture && is(&[ShareKind::Window, ShareKind::Display]),
            Choice::Transparency => self.picture && is(&[ShareKind::Spout, ShareKind::Lantern]),
        }
    }

    fn shown(&self, choice: Choice, kind: Option<ShareKind>) -> bool {
        let on = match choice {
            Choice::Picture => return self.picture || !self.applies(choice, kind),
            Choice::Sound if !self.picture => return true,
            Choice::Sound => self.sound,
            Choice::HideFrame => self.hide_frame,
            Choice::Pointer => self.pointer,
            Choice::Transparency => self.transparency,
        };
        on && self.applies(choice, kind)
    }

    pub fn options(&self, kind: ShareKind) -> ShareOptions {
        let kind = Some(kind);
        ShareOptions {
            sound: match (self.shown(Choice::Picture, kind), self.applies(Choice::Picture, kind) && self.shown(Choice::Sound, kind)) {
                (false, _) => Sound::Only,
                (true, true) => Sound::With,
                (true, false) => Sound::Off,
            },
            show_cursor: self.shown(Choice::Pointer, kind),
            hide_frame: self.shown(Choice::HideFrame, kind),
            alpha: self.shown(Choice::Transparency, kind),
            frame_rate: self.frame_rate,
        }
    }
}

pub fn same(a: &Shareable, b: &Shareable) -> bool {
    a.kind == b.kind && a.handle == b.handle && a.title == b.title
}

fn detail(choice: &Shareable) -> String {
    match choice.kind {
        ShareKind::Display => format!("{} x {}{}", choice.width, choice.height, if choice.primary { " · main display" } else { "" }),
        ShareKind::Camera => format!("Camera · {} x {}", choice.width, choice.height),
        ShareKind::Spout => format!("Spout · {} x {}", choice.width, choice.height),
        ShareKind::Lantern if choice.width > 0 => format!("Lantern · {} x {}", choice.width, choice.height),
        ShareKind::Lantern => "Lantern".into(),
        ShareKind::Window => choice.process.clone(),
    }
}

fn heading<'a>(meta: &'a str, loading: bool) -> Element<'a, Message> {
    let (title, ink) = if loading { ("Looking", theme::TEXT_DISABLED) } else { ("Look again", theme::ZINC_50) };
    let face = container(widgets::label(title, 13.0, theme::FONT_MEDIUM, ink)).padding([0, 10]).center_y(28);
    let again: Element<'a, Message> = if loading {
        face.into()
    } else {
        mouse_area(motion::hover_surface(face, theme::WINDOW_CONTROL, theme::WINDOW_CONTROL_HOVER)).on_press(Message::LookAgain).interaction(iced::mouse::Interaction::Pointer).into()
    };
    let bar = row![
        widgets::label("Available", 15.0, theme::FONT_MEDIUM, theme::ZINC_50),
        widgets::label(meta, 13.0, theme::FONT_REGULAR, theme::TEXT_SECONDARY),
        Space::new().width(Length::Fill),
        again,
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    container(bar).padding(Padding { top: 4.0, right: 0.0, bottom: 4.0, left: 8.0 }).into()
}

fn option<'a>(glyph: &'static [u8], title: &'a str, detail: &'a str, trailing: Element<'a, Message>, dim: bool) -> Element<'a, Message> {
    let (ink, secondary) = if dim { (theme::TEXT_DISABLED, theme::TEXT_DISABLED) } else { (theme::ZINC_50, theme::TEXT_SECONDARY) };
    let mut lines = column![line(title, 15.0, theme::FONT_REGULAR, ink)].width(Length::Fill);
    if !detail.is_empty() {
        lines = lines.push(line(detail, 13.0, theme::FONT_REGULAR, secondary));
    }
    let content = row![widgets::icon(glyph, 18.0, ink), lines, trailing].spacing(12).align_y(Alignment::Center);
    container(content).padding([0, 8]).center_y(52).width(Length::Fill).into()
}

fn toggle<'a>(choices: &Choices, choice: Choice, kind: Option<ShareKind>, glyph: &'static [u8], title: &'a str, detail: &'a str) -> Element<'a, Message> {
    let on = choices.shown(choice, kind);
    let applies = choices.applies(choice, kind);
    let switch = if applies { motion::switch(on, move |on| Message::SetChoice(choice, on)) } else { motion::switch_disabled(on) };
    option(glyph, title, detail, switch, !applies)
}

fn chip<'a>(rate: i32, chosen: bool, enabled: bool) -> Element<'a, Message> {
    let ink = if enabled { theme::ZINC_50 } else { theme::TEXT_DISABLED };
    let face = container(widgets::label(rate.to_string(), 13.0, theme::FONT_MEDIUM, ink)).center_x(44).center_y(30);
    let looks = if enabled { [theme::ROUND, theme::ROUND_HOVER, theme::CHOSEN, theme::CHOSEN_HOVER] } else { [theme::ROUND, theme::ROUND, theme::CHOSEN_DIM, theme::CHOSEN_DIM] };
    let surface = motion::choice_surface(face, chosen, looks);
    if enabled { mouse_area(surface).on_press(Message::FrameRate(rate)).interaction(iced::mouse::Interaction::Pointer).into() } else { surface }
}

fn share_button<'a>(ready: bool) -> Element<'a, Message> {
    let face = container(widgets::label("Share", 15.0, theme::FONT_MEDIUM, theme::ZINC_50)).center_x(Length::Fill).center_y(44);
    let hover = if ready { theme::SHARE_READY_HOVER } else { theme::SHARE_WAITING };
    let surface = motion::choice_surface(face, ready, [theme::SHARE_WAITING, theme::SHARE_WAITING, theme::SHARE_READY, hover]);
    if ready { mouse_area(surface).on_press(Message::ShareChosen).interaction(iced::mouse::Interaction::Pointer).into() } else { surface }
}

pub fn view<'a>(snapshot: &'a Snapshot, listed: Option<&'a [Shareable]>, picked: Option<&Shareable>, choices: &Choices) -> Body<'a> {
    let picked = picked.filter(|picked| listed.unwrap_or_default().iter().any(|choice| same(choice, picked)));
    let meta = if snapshot.offer_cameras { "" } else { "Cameras off in Settings" };
    let mut list = column![];
    match listed {
        None => list = list.push(widgets::small_empty(icons::MONITOR, "Looking")),
        Some([]) => list = list.push(widgets::small_empty(icons::MONITOR, "Nothing else to share")),
        Some(listed) => {
            for (index, choice) in listed.iter().enumerate() {
                let chosen = picked.is_some_and(|picked| same(choice, picked));
                let check: Element<'a, Message> = if chosen { widgets::icon(icons::CHECK, 18.0, theme::ZINC_950) } else { Space::new().width(18).into() };
                list = list.push(
                    Row::new(glyph(choice.kind), choice.label(), detail(choice))
                        .chosen(chosen)
                        .trailing(check)
                        .on_press(Message::Pick(index))
                        .view(),
                );
            }
        }
    }
    let mut page = column![heading(meta, snapshot.picker.is_none()), motion::grow(list)];
    let kind = picked.map(|picked| picked.kind);
    let picture_detail = if choices.shown(Choice::Picture, kind) { "" } else { "Sound only, which a phone can play" };
    let rates_enabled = choices.shown(Choice::Picture, kind);
    let rates = row(SHARE_FRAME_RATES.into_iter().map(|rate| chip(rate, choices.frame_rate == rate, rates_enabled))).spacing(6);
    page = page
        .push(widgets::section("Options", false))
        .push(toggle(choices, Choice::Picture, kind, icons::IMAGE, "Share the picture", picture_detail))
        .push(toggle(choices, Choice::Sound, kind, icons::VOLUME, "Share its sound", "App sound, or the PC's for a display"))
        .push(toggle(choices, Choice::HideFrame, kind, icons::APP_WINDOW, "Hide the title bar", "Windows only, not custom title bars"))
        .push(toggle(choices, Choice::Pointer, kind, icons::POINTER, "Show the pointer", ""))
        .push(toggle(choices, Choice::Transparency, kind, icons::EYE, "Keep transparency", "Spout and Lantern only, twice the data"))
        .push(option(icons::GAUGE, "Frame rate", "", rates.into(), !rates_enabled));
    Body::list(page.into()).pill(share_button(picked.is_some()))
}
