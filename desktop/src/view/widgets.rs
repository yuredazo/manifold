use iced::advanced::layout::{self, Layout};
use iced::advanced::text::{self as advanced_text, Paragraph as _, Renderer as _, paragraph};
use iced::advanced::widget::{Tree, tree};
use iced::advanced::svg::{self as advanced_svg, Renderer as _};
use iced::advanced::{Widget, renderer};
use iced::widget::text::Wrapping;
use iced::widget::{Space, column, container, mouse_area, row, svg, text};
use iced::{Alignment, Element, Length, Padding, Pixels, Rectangle, Renderer, Size, Theme, alignment, mouse};

use super::{icons, motion, theme};

pub fn icon<'a, Message: 'a>(bytes: &'static [u8], size: f32, color: iced::Color) -> Element<'a, Message> {
    Element::new(Glyph { handle: svg::Handle::from_memory(bytes), size, color })
}

// wgpu paints an icon in a colour's RGB but keeps the SVG's own alpha, so a see-through colour has to travel as opacity.
struct Glyph {
    handle: svg::Handle,
    size: f32,
    color: iced::Color,
}

impl<Message> Widget<Message, Theme, Renderer> for Glyph {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.size), Length::Fixed(self.size))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, _limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(self.size, self.size))
    }

    fn draw(&self, _tree: &Tree, renderer: &mut Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {
        let color = theme::ink(self.color);
        let glyph = advanced_svg::Svg { handle: self.handle.clone(), color: Some(iced::Color { a: 1.0, ..color }), rotation: iced::Radians(0.0), opacity: color.a };
        renderer.draw_svg(glyph, layout.bounds(), layout.bounds());
    }
}

pub fn label<'a>(content: impl text::IntoFragment<'a>, size: f32, font: iced::Font, color: iced::Color) -> text::Text<'a> {
    text(content).size(size).font(font).style(theme::tinted(color)).wrapping(Wrapping::None)
}

fn pressable<'a, Message: Clone + 'a>(face: impl Into<Element<'a, Message>>, rest: theme::Look, hover: theme::Look, on_press: Message) -> Element<'a, Message> {
    mouse_area(motion::hover_surface(face, rest, hover)).on_press(on_press).interaction(iced::mouse::Interaction::Pointer).into()
}

pub fn window_button<'a, Message: Clone + 'a>(glyph: &'static [u8], rest: theme::Look, hover: theme::Look, on_press: Message) -> Element<'a, Message> {
    pressable(container(icon(glyph, 16.0, theme::TEXT_SECONDARY)).center(32), rest, hover, on_press)
}

pub fn icon_button<'a, Message: Clone + 'a>(glyph: &'static [u8], on_press: Message) -> Element<'a, Message> {
    pressable(container(icon(glyph, 18.0, theme::ZINC_50)).center(32), theme::WINDOW_CONTROL, theme::WINDOW_CONTROL_HOVER, on_press)
}

pub fn toggle_button<'a, Message: Clone + 'a>(glyph: &'static [u8], on: bool, on_press: Message) -> Element<'a, Message> {
    let (rest, hover) = if on { (theme::ROUND, theme::ROUND_HOVER) } else { (theme::WINDOW_CONTROL, theme::WINDOW_CONTROL_HOVER) };
    pressable(container(icon(glyph, 18.0, theme::ZINC_50)).center(32), rest, hover, on_press)
}

pub fn disabled_button<'a, Message: 'a>(glyph: &'static [u8]) -> Element<'a, Message> {
    container(icon(glyph, 18.0, theme::TEXT_DISABLED)).center(32).into()
}

pub fn round_button<'a, Message: Clone + 'a>(glyph: &'static [u8], on_press: Message) -> Element<'a, Message> {
    pressable(container(icon(glyph, 16.0, theme::ZINC_50)).center(32), theme::ROUND, theme::ROUND_HOVER, on_press)
}

pub fn quiet_button<'a, Message: Clone + 'a>(glyph: Option<&'static [u8]>, title: &'a str, on_press: Message) -> Element<'a, Message> {
    let mut face = row![].spacing(8).align_y(Alignment::Center);
    if let Some(glyph) = glyph {
        face = face.push(icon(glyph, 16.0, theme::ZINC_50));
    }
    let face = face.push(label(title, 14.0, theme::FONT_MEDIUM, theme::ZINC_50));
    pressable(container(face).padding([0, 16]).center_y(36), theme::QUIET, theme::QUIET_HOVER, on_press)
}

#[derive(Clone, Copy)]
pub enum Weight {
    Filled,
    Quiet,
    Danger,
}

pub fn button<'a, Message: Clone + 'a>(title: &'a str, weight: Weight, on_press: Message) -> Element<'a, Message> {
    let (rest, hover, ink) = match weight {
        Weight::Filled => (theme::PRIMARY, theme::PRIMARY_HOVER, theme::ZINC_950),
        Weight::Quiet => (theme::OPTION, theme::OPTION_HOVER, theme::ZINC_50),
        Weight::Danger => (theme::DANGER, theme::DANGER_HOVER_LOOK, theme::DANGER_INK),
    };
    pressable(container(label(title, 14.0, theme::FONT_MEDIUM, ink)).center_x(Length::Fill).center_y(44), rest, hover, on_press)
}

pub fn page_title<'a, Message: 'a>(title: &'a str, action: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let mut line = row![container(label(title, 22.0, theme::FONT_SEMIBOLD, theme::ZINC_50)).width(Length::Fill)].align_y(Alignment::Center);
    if let Some(action) = action {
        line = line.push(action);
    }
    container(line).height(40).padding(Padding { top: 0.0, right: 8.0, bottom: 0.0, left: 16.0 }).center_y(40).into()
}

pub fn section<'a, Message: 'a>(title: &'a str, first: bool) -> Element<'a, Message> {
    section_with(title, String::new(), first)
}

pub fn section_with<'a, Message: 'a>(title: &'a str, meta: String, first: bool) -> Element<'a, Message> {
    let line = row![
        line(title, 15.0, theme::FONT_MEDIUM, theme::ZINC_50),
        label(meta, 13.0, theme::FONT_REGULAR, theme::TEXT_SECONDARY),
    ]
    .spacing(8)
    .align_y(Alignment::Center);
    container(line).padding(Padding { top: if first { 4.0 } else { 20.0 }, right: 8.0, bottom: 4.0, left: 8.0 }).into()
}

pub fn tile<'a, Message: 'a>(glyph: &'static [u8], lit: bool) -> Element<'a, Message> {
    let (fill, ink) = if lit { (theme::ZINC_200, theme::ZINC_950) } else { (theme::ZINC_800, theme::TEXT_SECONDARY) };
    container(icon(glyph, 18.0, ink)).center(36).style(theme::tile_fill(fill)).into()
}

pub fn chevron<'a, Message: 'a>() -> Element<'a, Message> {
    container(icon(icons::CHEVRON_RIGHT, 18.0, theme::TEXT_SECONDARY)).center_x(24).into()
}

pub struct Row<'a, Message> {
    glyph: &'static [u8],
    lit: bool,
    dim: bool,
    chosen: Option<bool>,
    title: String,
    detail: String,
    trailing: Vec<Element<'a, Message>>,
    on_press: Option<Message>,
}

impl<'a, Message: Clone + 'a> Row<'a, Message> {
    pub fn new(glyph: &'static [u8], title: impl Into<String>, detail: impl Into<String>) -> Self {
        Self { glyph, lit: false, dim: false, chosen: None, title: title.into(), detail: detail.into(), trailing: Vec::new(), on_press: None }
    }

    pub fn lit(mut self, lit: bool) -> Self {
        self.lit = lit;
        self
    }

    pub fn dim(mut self, dim: bool) -> Self {
        self.dim = dim;
        self
    }

    pub fn chosen(mut self, chosen: bool) -> Self {
        self.chosen = Some(chosen);
        self
    }

    pub fn trailing(mut self, element: impl Into<Element<'a, Message>>) -> Self {
        self.trailing.push(element.into());
        self
    }

    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }

    pub fn view(self) -> Element<'a, Message> {
        let (title, detail) = if self.dim { (theme::TEXT_DISABLED, theme::TEXT_DISABLED) } else { (theme::ZINC_50, theme::TEXT_SECONDARY) };
        let mut lines = column![line(self.title, 15.0, theme::FONT_MEDIUM, title)].width(Length::Fill);
        if !self.detail.is_empty() {
            lines = lines.push(line(self.detail, 13.0, theme::FONT_REGULAR, detail));
        }
        let mut content = row![tile(self.glyph, self.lit && !self.dim), lines].spacing(12).align_y(Alignment::Center);
        for element in self.trailing {
            content = content.push(element);
        }
        let body = container(content).padding([6, 8]).width(Length::Fill);
        match (self.on_press, self.chosen) {
            (Some(message), Some(chosen)) => {
                let surface = motion::choice_surface(body, chosen, [theme::ROW, theme::ROW_HOVER, theme::PICKED, theme::PICKED_HOVER]);
                mouse_area(surface).on_press(message).interaction(iced::mouse::Interaction::Pointer).into()
            }
            (Some(message), None) => pressable(body, theme::ROW, theme::ROW_HOVER, message),
            (None, _) => body.into(),
        }
    }
}

pub fn notice<'a, Message: Clone + 'a>(glyph: &'static [u8], words: String, action: Option<(&'a str, Message)>) -> Element<'a, Message> {
    let mut line = row![tile(glyph, false), container(text(words).size(13).style(theme::tinted(theme::ZINC_50))).width(Length::Fill)]
        .spacing(12)
        .align_y(Alignment::Center);
    if let Some((title, message)) = action {
        line = line.push(pressable(container(label(title, 13.0, theme::FONT_MEDIUM, theme::ZINC_50)).padding([0, 12]).center_y(32), theme::QUIET, theme::QUIET_HOVER, message));
    }
    container(line).padding([8, 8]).width(Length::Fill).into()
}

pub fn filled_pill<'a, Message: Clone + 'a>(glyph: &'static [u8], title: &'a str, on_press: Message) -> Element<'a, Message> {
    let face = row![icon(glyph, 18.0, theme::ZINC_950), label(title, 15.0, theme::FONT_MEDIUM, theme::ZINC_950)].spacing(8).align_y(Alignment::Center);
    pressable(container(face).center_x(Length::Fill).center_y(44), theme::PRIMARY, theme::PRIMARY_HOVER, on_press)
}

fn circle<'a, Message: 'a>(glyph: &'static [u8]) -> Element<'a, Message> {
    container(icon(glyph, 22.0, theme::TEXT_SECONDARY)).center(48).style(theme::fill(theme::ZINC_800, theme::PILL_RADIUS)).into()
}

pub fn empty<'a, Message: Clone + 'a>(glyph: &'static [u8], title: &'a str, line: &'a str, action: Option<Element<'a, Message>>) -> Element<'a, Message> {
    let words = column![
        text(title).size(16).font(theme::FONT_SEMIBOLD).style(theme::tinted(theme::ZINC_50)).center(),
        text(line).size(13).style(theme::tinted(theme::TEXT_SECONDARY)).center(),
    ]
    .spacing(4)
    .align_x(Alignment::Center);
    let mut block = column![circle(glyph), Space::new().height(12), words].align_x(Alignment::Center);
    if let Some(action) = action {
        block = block.push(Space::new().height(16)).push(action);
    }
    container(block).center_x(Length::Fill).padding(24).into()
}

pub fn small_empty<'a, Message: 'a>(glyph: &'static [u8], line: &'a str) -> Element<'a, Message> {
    let block = column![circle(glyph), text(line).size(13).style(theme::tinted(theme::TEXT_SECONDARY)).center()].spacing(12).align_x(Alignment::Center);
    container(block).center_x(Length::Fill).padding([16, 24]).into()
}

// One line that ends in an ellipsis when it doesn't fit, since iced only wraps or clips.
pub fn line<'a, Message: 'a>(content: impl Into<String>, size: f32, font: iced::Font, color: iced::Color) -> Element<'a, Message> {
    Element::new(Line { content: content.into(), size: Pixels(size), font, color })
}

struct Line {
    content: String,
    size: Pixels,
    font: iced::Font,
    color: iced::Color,
}

type Paragraph = <Renderer as advanced_text::Renderer>::Paragraph;

#[derive(Default)]
struct LineState {
    paragraph: paragraph::Plain<Paragraph>,
    content: String,
    width: Option<f32>,
}

fn plain(content: &str, size: Pixels, font: iced::Font, width: f32) -> advanced_text::Text<&str, iced::Font> {
    advanced_text::Text {
        content,
        bounds: Size::new(width, f32::INFINITY),
        size,
        line_height: advanced_text::LineHeight::default(),
        font,
        align_x: advanced_text::Alignment::Default,
        align_y: alignment::Vertical::Top,
        shaping: advanced_text::Shaping::Auto,
        wrapping: advanced_text::Wrapping::None,
    }
}

fn fitted(content: &str, size: Pixels, font: iced::Font, width: f32) -> String {
    let fits = |text: &str| Paragraph::with_text(plain(text, size, font, f32::INFINITY)).min_width() <= width;
    if fits(content) {
        return content.to_string();
    }
    let ends: Vec<usize> = content.char_indices().map(|(at, _)| at).skip(1).collect();
    let (mut low, mut high) = (0, ends.len());
    while low < high {
        let middle = (low + high).div_ceil(2);
        if fits(&format!("{}…", content[..ends[middle - 1]].trim_end())) { low = middle } else { high = middle - 1 }
    }
    if low == 0 { "…".to_string() } else { format!("{}…", content[..ends[low - 1]].trim_end()) }
}

impl<Message> Widget<Message, Theme, Renderer> for Line {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<LineState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(LineState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, _renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let state = tree.state.downcast_mut::<LineState>();
        let width = limits.max().width;
        if state.content != self.content || state.width.is_none_or(|known| (known - width).abs() >= 0.25) {
            let shown = fitted(&self.content, self.size, self.font, width);
            let _ = state.paragraph.update(plain(&shown, self.size, self.font, f32::INFINITY));
            state.content.clone_from(&self.content);
            state.width = Some(width);
        }
        layout::Node::new(Size::new(width, state.paragraph.min_bounds().height))
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, viewport: &Rectangle) {
        let state = tree.state.downcast_ref::<LineState>();
        renderer.fill_paragraph(state.paragraph.raw(), layout.bounds().position(), theme::ink(self.color), *viewport);
    }
}
