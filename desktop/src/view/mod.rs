mod devices;
mod icons;
mod motion;
mod picker;
mod reorder;
mod settings;
mod share;
mod sheets;
mod theme;
mod watch;
mod widgets;

use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, PoisonError};

use iced::futures::channel::mpsc;
use iced::widget::{Space, Stack, column, container, mouse_area, opaque, row, stack};
use iced::{Alignment, Element, Length, Padding, Size, Subscription, Task, Theme, keyboard, window};
use manifold_protocol::stream::StreamProfile;

use crate::capture::Shareable;
use crate::hub::{Command, DeviceView, Helper, Input, Pairing, Permission, Snapshot};

const WINDOW_SIZE: Size = Size::new(380.0, 600.0);
const SAVE_POSITION_EVERY: std::time::Duration = std::time::Duration::from_millis(500);
const OUTFIT_REGULAR: &[u8] = include_bytes!("../../assets/fonts/Outfit-Regular.ttf");
const OUTFIT_MEDIUM: &[u8] = include_bytes!("../../assets/fonts/Outfit-Medium.ttf");
const OUTFIT_SEMIBOLD: &[u8] = include_bytes!("../../assets/fonts/Outfit-SemiBold.ttf");
const BAR_HEIGHT: f32 = 48.0;
const PILL_HEIGHT: f32 = 44.0;
const FLOAT_INSET: f32 = 12.0;
const PLACES: usize = 9;

pub enum Event {
    Snapshot(Arc<Snapshot>),
    Show,
    Quit,
}

static EVENTS: Mutex<Option<mpsc::UnboundedReceiver<Event>>> = Mutex::new(None);

fn incoming() -> mpsc::UnboundedReceiver<Event> {
    EVENTS.lock().unwrap_or_else(PoisonError::into_inner).take().unwrap_or_else(|| mpsc::unbounded().1)
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Watch,
    Share,
    Devices,
}

#[derive(Clone, PartialEq)]
enum Sheet {
    Pair,
    PairAddress,
    Address,
    Delay,
    Unpair(String),
}

#[derive(Clone, PartialEq)]
enum Place {
    Tab(Page),
    Screen(Screen),
}

impl Place {
    fn key(&self) -> usize {
        match self {
            Place::Tab(page) => *page as usize,
            Place::Screen(Screen::Device(_)) => 3,
            Place::Screen(Screen::Picker) => 4,
            Place::Screen(Screen::Settings) => 5,
            Place::Screen(Screen::Acknowledgements) => 6,
            Place::Screen(Screen::Privacy) => 7,
            Place::Screen(Screen::Changelog) => 8,
        }
    }
}

#[derive(Clone, PartialEq)]
enum Screen {
    Device(String),
    Picker,
    Settings,
    Acknowledgements,
    Privacy,
    Changelog,
}

#[derive(Clone)]
enum Message {
    Hub(Arc<Snapshot>),
    Show,
    Quit,
    Opened(u64),
    Moved,
    SavePosition,
    Close,
    Drag,
    Minimize,
    Page(usize),
    Open(Sheet),
    OpenScreen(Screen),
    Back,
    PageGone(u64),
    Escape,
    PairFromWatch,
    OpenPicker,
    LookAgain,
    Pick(usize),
    SetChoice(picker::Choice, bool),
    FrameRate(i32),
    ShareChosen,
    OpenUrl(&'static str),
    OpenNotices,
    Set(settings::Setting, bool),
    Listen(bool),
    Watch(String, String),
    StopWatching(String, String),
    Unshare(String),
    WatchHere(String, bool),
    MoveShare(String, usize),
    Pause(bool),
    StopControl(String),
    DismissProblem,
    CloseSheet,
    SheetGone,
    Typed(String),
    PairWith(String),
    OpenPairing,
    ClosePairing,
    ConfirmPairing(bool),
    CancelPairing,
    DismissPairing,
    Copy(String),
    LookUpPublic,
    SetProfile(StreamProfile),
    Allow(String, Permission, bool),
    Unpair(String),
}

pub struct Body<'a> {
    content: Element<'a, Message>,
    centered: bool,
    action: Option<Element<'a, Message>>,
    pill: Option<Element<'a, Message>>,
}

impl<'a> Body<'a> {
    fn list(content: Element<'a, Message>) -> Self {
        Self { content, centered: false, action: None, pill: None }
    }

    fn centered(content: Element<'a, Message>) -> Self {
        Self { content, centered: true, action: None, pill: None }
    }

    fn action(mut self, action: Element<'a, Message>) -> Self {
        self.action = Some(action);
        self
    }

    fn pill(mut self, pill: Element<'a, Message>) -> Self {
        self.pill = Some(pill);
        self
    }
}

struct App {
    out: Sender<Input>,
    started_hidden: bool,
    window: Option<u64>,
    moved: bool,
    snapshot: Option<Arc<Snapshot>>,
    page: Page,
    screen: Option<Screen>,
    leaving: Option<(Place, u64)>,
    forward: bool,
    turns: u64,
    picked: Option<Shareable>,
    // The last list the picker received, shown while it looks again so the screen keeps its shape.
    listed: Option<Vec<Shareable>>,
    choices: picker::Choices,
    sheet: Option<Sheet>,
    sheet_open: bool,
    typed: String,
    // The last pairing state shown, kept so the dialog keeps its words while it fades out.
    pairing: Pairing,
    shown_device: Option<DeviceView>,
}

pub fn run(hidden: bool, out: Sender<Input>, events: mpsc::UnboundedReceiver<Event>) -> iced::Result {
    *EVENTS.lock().unwrap_or_else(PoisonError::into_inner) = Some(events);
    iced::application(move || App::boot(hidden, out.clone()), App::update, App::view)
        .title("Manifold")
        .theme(Theme::Dark)
        .style(|_app, _theme| iced::theme::Style { background_color: theme::ZINC_950, text_color: theme::ZINC_50 })
        .window(window::Settings {
            size: WINDOW_SIZE,
            position: window::Position::Centered,
            resizable: false,
            visible: false,
            exit_on_close_request: false,
            decorations: false,
            platform_specific: window::settings::PlatformSpecific {
                undecorated_shadow: true,
                corner_preference: window::settings::platform::CornerPreference::Round,
                ..Default::default()
            },
            ..Default::default()
        })
        .font(OUTFIT_REGULAR)
        .font(OUTFIT_MEDIUM)
        .font(OUTFIT_SEMIBOLD)
        .default_font(theme::FONT_REGULAR)
        .subscription(|app| {
            Subscription::batch([
                if app.moved { iced::time::every(SAVE_POSITION_EVERY).map(|_| Message::SavePosition) } else { Subscription::none() },
                window::close_requests().map(|_id| Message::Close),
                // Every press counts, since a focused field takes Escape for itself and one press should still close the sheet.
                iced::event::listen_with(|event, _status, _window| match event {
                    iced::Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Escape), .. }) => Some(Message::Escape),
                    iced::Event::Window(window::Event::Moved(_)) => Some(Message::Moved),
                    _ => None,
                }),
                Subscription::run(incoming).map(|event| match event {
                    Event::Snapshot(snapshot) => Message::Hub(snapshot),
                    Event::Show => Message::Show,
                    Event::Quit => Message::Quit,
                }),
            ])
        })
        .run()
}

fn show() -> Task<Message> {
    window::latest().and_then(|id| window::set_mode(id, window::Mode::Windowed).chain(window::minimize(id, false)).chain(window::gain_focus(id)))
}

impl App {
    fn boot(started_hidden: bool, out: Sender<Input>) -> (Self, Task<Message>) {
        let app = Self { out, started_hidden, window: None, moved: false, snapshot: None, page: Page::Watch, screen: None, leaving: None, forward: true, turns: 0, picked: None, listed: None, choices: picker::Choices::default(), sheet: None, sheet_open: false, typed: String::new(), pairing: Pairing::None, shown_device: None };
        (app, window::latest().and_then(window::raw_id::<Message>).map(Message::Opened))
    }

    fn send(&self, command: Command) {
        let _ = self.out.send(Input::Command(command));
    }

    fn place(&self) -> Place {
        self.screen.clone().map_or(Place::Tab(self.page), Place::Screen)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let before = self.place();
        let task = self.handle(message);
        let after = self.place();
        if let (Place::Screen(Screen::Device(key)), Some(snapshot)) = (&after, &self.snapshot)
            && let Some(device) = snapshot.devices.iter().find(|device| &device.key == key)
        {
            self.shown_device = Some(device.clone());
        }
        if before != after {
            self.turns += 1;
            self.forward = after.key() > before.key();
            self.leaving = Some((before, self.turns));
        }
        task
    }

    fn handle(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Hub(snapshot) => {
                if snapshot.pairing != Pairing::None {
                    self.pairing = snapshot.pairing.clone();
                }
                if let Some(list) = &snapshot.picker {
                    self.listed = Some(list.clone());
                }
                if let Some(Screen::Device(key)) = &self.screen
                    && !snapshot.devices.iter().any(|device| &device.key == key)
                {
                    self.screen = None;
                }
                if let Some(Sheet::Unpair(key)) = &self.sheet
                    && !snapshot.devices.iter().any(|device| &device.key == key)
                {
                    self.close_sheet();
                }
                self.snapshot = Some(snapshot);
            }
            Message::Opened(raw) => {
                crate::set_window_icon(raw);
                crate::placement::restore(raw);
                self.window = Some(raw);
                if !self.started_hidden {
                    return show();
                }
            }
            Message::Moved => self.moved = true,
            Message::SavePosition => self.save_position(),
            Message::Show => return show(),
            Message::Close => {
                self.save_position();
                let to_tray = self.started_hidden || self.snapshot.as_ref().is_some_and(|snapshot| snapshot.close_to_tray);
                if to_tray {
                    return window::latest().and_then(|id| window::set_mode(id, window::Mode::Hidden));
                }
                return self.quit();
            }
            Message::Quit => {
                self.save_position();
                return self.quit();
            }
            Message::Drag => return window::latest().and_then(window::drag),
            Message::Minimize => return window::latest().and_then(|id| window::minimize(id, true)),
            Message::Page(index) => {
                self.page = [Page::Watch, Page::Share, Page::Devices][index];
            }
            Message::Open(sheet) => return self.open(sheet),
            Message::OpenScreen(screen) => self.screen = Some(screen),
            Message::Back => self.back(),
            Message::PageGone(turn) => {
                if self.leaving.as_ref().is_some_and(|(_, leaving)| *leaving == turn) {
                    self.leaving = None;
                }
            }
            Message::Escape => {
                if self.sheet_open {
                    self.close_sheet();
                } else if !self.pairing_active() {
                    self.back();
                }
            }
            Message::PairFromWatch => {
                self.page = Page::Devices;
                return self.open(Sheet::Pair);
            }
            Message::CloseSheet => self.close_sheet(),
            Message::SheetGone => {
                if !self.sheet_open {
                    self.sheet = None;
                }
                if !self.pairing_active() {
                    self.pairing = Pairing::None;
                }
            }
            Message::Typed(typed) => self.typed = typed,
            Message::PairWith(address) => {
                let address = address.trim().to_string();
                if !address.is_empty() {
                    self.close_sheet();
                    self.send(Command::Pair(address));
                }
            }
            Message::OpenPairing => self.send(Command::OpenPairing),
            Message::ClosePairing => self.send(Command::ClosePairing),
            Message::ConfirmPairing(accept) => self.send(Command::ConfirmPairing(accept)),
            Message::CancelPairing => self.send(Command::CancelPairing),
            Message::DismissPairing => self.send(Command::DismissPairing),
            Message::Copy(value) => crate::system::copy_text(&value),
            Message::LookUpPublic => self.send(Command::LookUpPublic),
            Message::SetProfile(profile) => {
                self.send(Command::SetProfile(profile));
                self.close_sheet();
            }
            Message::Allow(key, permission, on) => self.send(Command::Allow(key, permission, on)),
            Message::Unpair(key) => {
                self.send(Command::Unpair(key));
                self.close_sheet();
                self.screen = None;
            }
            Message::OpenPicker => {
                self.picked = None;
                self.listed = None;
                self.screen = Some(Screen::Picker);
                self.send(Command::ListShareable);
            }
            Message::LookAgain => self.send(Command::ListShareable),
            Message::Pick(index) => self.picked = self.listed.as_ref().and_then(|list| list.get(index).cloned()),
            Message::SetChoice(choice, on) => self.choices.set(choice, on),
            Message::FrameRate(rate) => self.choices.set_frame_rate(rate),
            Message::ShareChosen => {
                if let Some(picked) = self.picked.take().filter(|picked| self.listed.as_ref().is_some_and(|list| list.iter().any(|choice| picker::same(choice, picked)))) {
                    let options = self.choices.options(picked.kind);
                    self.send(Command::Share(picked, options));
                    self.screen = None;
                    self.page = Page::Share;
                }
            }
            Message::OpenUrl(url) => crate::system::open_url(url),
            Message::OpenNotices => {
                if let Some(notices) = settings::notices_file() {
                    crate::system::open_url(&notices.display().to_string());
                }
            }
            Message::Set(setting, on) => self.send(match setting {
                settings::Setting::Autostart => Command::SetAutostart(on),
                settings::Setting::Tray => Command::SetCloseToTray(on),
                settings::Setting::AdminInput => Command::SetHelper(Helper::AdminInput, on),
                settings::Setting::SecureDesktop => Command::SetHelper(Helper::SecureDesktop, on),
                settings::Setting::Cameras => Command::SetOfferCameras(on),
            }),
            Message::Listen(on) => self.send(Command::Listen(on)),
            Message::Watch(device, feed) => self.send(Command::Watch(device, feed)),
            Message::StopWatching(device, feed) => self.send(Command::StopWatching(device, feed)),
            Message::Unshare(feed) => self.send(Command::Unshare(feed)),
            Message::WatchHere(feed, on) => self.send(Command::WatchHere(feed, on)),
            Message::MoveShare(feed, to) => self.send(Command::MoveShare(feed, to)),
            Message::Pause(paused) => self.send(Command::Pause(paused)),
            Message::StopControl(device) => self.send(Command::Allow(device, Permission::Control, false)),
            Message::DismissProblem => self.send(Command::DismissProblem),
        }
        Task::none()
    }

    fn back(&mut self) {
        self.screen = match self.screen {
            Some(Screen::Acknowledgements | Screen::Privacy | Screen::Changelog) => Some(Screen::Settings),
            _ => None,
        };
    }

    fn pairing_active(&self) -> bool {
        self.snapshot.as_ref().is_some_and(|snapshot| snapshot.pairing != Pairing::None)
    }

    fn open(&mut self, sheet: Sheet) -> Task<Message> {
        let finding = matches!(sheet, Sheet::Pair | Sheet::PairAddress);
        if finding && !matches!(self.sheet, Some(Sheet::Pair | Sheet::PairAddress)) {
            self.send(Command::Discover(true));
        }
        let focus = sheet == Sheet::PairAddress;
        self.sheet = Some(sheet);
        self.sheet_open = true;
        if focus { iced::widget::operation::focus(sheets::ADDRESS_FIELD) } else { Task::none() }
    }

    fn close_sheet(&mut self) {
        if matches!(self.sheet, Some(Sheet::Pair | Sheet::PairAddress)) && self.sheet_open {
            self.send(Command::Discover(false));
        }
        self.sheet_open = false;
    }

    fn modal<'a>(&'a self, snapshot: &'a Snapshot) -> Element<'a, Message> {
        if self.pairing != Pairing::None {
            let (dialog, dismiss) = sheets::pairing(&self.pairing);
            return motion::modal_host(Some(dialog), self.pairing_active(), dismiss, Message::SheetGone);
        }
        let dialog = self.sheet.as_ref().and_then(|sheet| sheets::sheet(sheet, snapshot, &self.typed, |key| self.device(snapshot, key)));
        motion::modal_host(dialog, self.sheet_open, Some(Message::CloseSheet), Message::SheetGone)
    }

    fn save_position(&mut self) {
        if std::mem::take(&mut self.moved) && let Some(window) = self.window {
            crate::placement::save(window);
        }
    }

    fn quit(&self) -> Task<Message> {
        crate::tray::remove();
        self.send(Command::Quit);
        iced::exit()
    }

    fn title_bar(&self) -> Element<'_, Message> {
        let mark = widgets::icon(icons::MARK, 20.0, theme::ZINC_50);
        let bar = row![
            mark,
            Space::new().width(Length::Fill),
            widgets::window_button(icons::SETTINGS, theme::WINDOW_CONTROL, theme::WINDOW_CONTROL_HOVER, Message::OpenScreen(Screen::Settings)),
            widgets::window_button(icons::MINUS, theme::WINDOW_CONTROL, theme::WINDOW_CONTROL_HOVER, Message::Minimize),
            widgets::window_button(icons::X, theme::CLOSE, theme::CLOSE_HOVER, Message::Close),
        ]
        .spacing(2)
        .align_y(Alignment::Center);
        mouse_area(container(bar).height(44).padding(Padding { top: 0.0, right: 6.0, bottom: 0.0, left: 14.0 }).center_y(44)).on_press(Message::Drag).into()
    }

    fn back_bar<'a>(&self, title: impl Into<String>) -> Element<'a, Message> {
        let bar = row![
            widgets::icon_button(icons::ARROW_LEFT, Message::Back),
            container(widgets::line(title, 16.0, theme::FONT_SEMIBOLD, theme::ZINC_50)).width(Length::Fill),
            widgets::window_button(icons::MINUS, theme::WINDOW_CONTROL, theme::WINDOW_CONTROL_HOVER, Message::Minimize),
            widgets::window_button(icons::X, theme::CLOSE, theme::CLOSE_HOVER, Message::Close),
        ]
        .spacing(4)
        .align_y(Alignment::Center);
        mouse_area(container(bar).height(44).padding([0, 6]).center_y(44)).on_press(Message::Drag).into()
    }

    fn screen<'a>(&'a self, screen: &Screen, snapshot: &'a Snapshot) -> Option<(String, Body<'a>)> {
        match screen {
            Screen::Device(key) => {
                let device = self.device(snapshot, key)?;
                Some((device.name.clone(), devices::device(device)))
            }
            Screen::Picker => Some(("Share".into(), picker::view(snapshot, self.listed.as_deref(), self.picked.as_ref(), &self.choices))),
            Screen::Settings => Some(("Settings".into(), settings::view(snapshot))),
            Screen::Acknowledgements => Some(("Acknowledgements".into(), settings::acknowledgements())),
            Screen::Privacy => Some(("Privacy Policy".into(), settings::privacy())),
            Screen::Changelog => Some(("Changelog".into(), settings::changelog())),
        }
    }

    fn device<'a>(&'a self, snapshot: &'a Snapshot, key: &str) -> Option<&'a DeviceView> {
        snapshot.devices.iter().find(|device| device.key == key).or(self.shown_device.as_ref().filter(|device| device.key == key))
    }

    fn tab_bar(&self) -> Element<'_, Message> {
        let labels = ["Watch", "Share", "Devices"]
            .into_iter()
            .map(|title| container(widgets::label(title, 14.0, theme::FONT_MEDIUM, theme::TEXT_SECONDARY)).center(Length::Fill).into())
            .collect();
        let active = match self.page {
            Page::Watch => 0,
            Page::Share => 1,
            Page::Devices => 2,
        };
        opaque(container(motion::tabs(labels, active, Message::Page)).height(BAR_HEIGHT).padding(6).style(theme::bar))
    }

    fn tab_content<'a>(&'a self, page: Page, snapshot: &'a Snapshot) -> Element<'a, Message> {
        let (title, body) = match page {
            Page::Watch => ("Watch", watch::view(snapshot)),
            Page::Share => ("Share", share::view(snapshot)),
            Page::Devices => ("Devices", devices::view(snapshot)),
        };
        let reserved = FLOAT_INSET + BAR_HEIGHT + body.pill.as_ref().map_or(0.0, |_| PILL_HEIGHT + FLOAT_INSET);
        let heading = widgets::page_title(title, body.action);
        let content: Element<'_, Message> = if body.centered {
            let middle = container(body.content).center(Length::Fill).padding(Padding { bottom: reserved, ..Padding::ZERO });
            stack![column![heading], middle].width(Length::Fill).height(Length::Fill).into()
        } else {
            let list = column![heading, container(body.content).padding(Padding { top: 0.0, right: 8.0, bottom: reserved + 8.0, left: 8.0 })];
            theme::clean_scroll(list).height(Length::Fill).into()
        };
        stack![content, pill_layer(body.pill, BAR_HEIGHT + FLOAT_INSET)].into()
    }

    fn tab_bar_layer(&self) -> Element<'_, Message> {
        container(column![Space::new().height(Length::Fill), self.tab_bar()]).padding(FLOAT_INSET).width(Length::Fill).height(Length::Fill).into()
    }

    fn place_view<'a>(&'a self, place: &Place, snapshot: &'a Snapshot, chrome: bool) -> Element<'a, Message> {
        match place {
            Place::Tab(page) if chrome => stack![column![self.title_bar(), self.tab_content(*page, snapshot)], self.tab_bar_layer()].into(),
            Place::Tab(page) => self.tab_content(*page, snapshot),
            Place::Screen(screen) => {
                let Some((title, body)) = self.screen(screen, snapshot) else { return Space::new().width(Length::Fill).height(Length::Fill).into() };
                let reserved = body.pill.as_ref().map_or(0.0, |_| PILL_HEIGHT + FLOAT_INSET);
                let content = theme::clean_scroll(container(body.content).padding(Padding { top: 0.0, right: 8.0, bottom: reserved + 8.0, left: 8.0 })).height(Length::Fill);
                column![self.back_bar(title), stack![content, pill_layer(body.pill, 0.0)]].into()
            }
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let Some(snapshot) = self.snapshot.as_deref() else {
            return Space::new().width(Length::Fill).height(Length::Fill).into();
        };
        let current = self.place();
        let still_chrome = matches!(current, Place::Tab(_)) && self.leaving.as_ref().is_none_or(|(place, _)| matches!(place, Place::Tab(_)));
        // iced keeps widget state by position, so each place has its own layer and keeps its scroll offset while it fades.
        let mut layers: Vec<Element<'_, Message>> = (0..PLACES).map(|_| Space::new().width(Length::Fill).height(Length::Fill).into()).collect();
        if let Some((place, turn)) = &self.leaving {
            layers[place.key()] = motion::leaving(self.place_view(place, snapshot, !still_chrome), place.key(), self.forward, Message::PageGone(*turn));
        }
        layers[current.key()] = motion::page(self.place_view(&current, snapshot, !still_chrome), current.key(), self.forward, self.leaving.is_some());
        let pages = Stack::with_children(layers).width(Length::Fill).height(Length::Fill);
        if still_chrome {
            return stack![column![self.title_bar(), pages], self.tab_bar_layer(), self.modal(snapshot)].into();
        }
        stack![pages, self.modal(snapshot)].into()
    }
}

// The page's floating button belongs to the page, so it arrives and leaves with it instead of popping in over the switch.
fn pill_layer<'a>(pill: Option<Element<'a, Message>>, below: f32) -> Element<'a, Message> {
    let Some(pill) = pill else { return Space::new().into() };
    let padding = Padding { top: FLOAT_INSET, right: FLOAT_INSET, bottom: FLOAT_INSET + below, left: FLOAT_INSET };
    container(column![Space::new().height(Length::Fill), pill]).padding(padding).width(Length::Fill).height(Length::Fill).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_screen_has_a_layer_of_its_own() {
        let screens = [Screen::Device(String::new()), Screen::Picker, Screen::Settings, Screen::Acknowledgements, Screen::Privacy, Screen::Changelog];
        let mut keys: Vec<usize> = [Page::Watch, Page::Share, Page::Devices].map(Place::Tab).into_iter().chain(screens.map(Place::Screen)).map(|place| place.key()).collect();
        keys.sort_unstable();
        assert_eq!(keys, (0..PLACES).collect::<Vec<_>>());
    }
}
