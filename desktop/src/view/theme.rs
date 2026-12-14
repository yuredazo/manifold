use std::cell::Cell;

use iced::font::{Family, Weight};
use iced::widget::{container, scrollable, text, text_input};
use iced::{Background, Border, Color, Font, Shadow, Theme, Vector, border};

// iced has no group opacity, so styles read the opacity a modal or a moving page is drawing at.
thread_local! {
    static OPACITY: Cell<f32> = const { Cell::new(1.0) };
    static INK: Cell<Option<(Color, f32)>> = const { Cell::new(None) };
}

pub fn with_opacity<T>(opacity: f32, draw: impl FnOnce() -> T) -> T {
    let outer = OPACITY.replace(opacity * OPACITY.get());
    let drawn = draw();
    OPACITY.set(outer);
    drawn
}

pub fn with_ink<T>(ink: Option<Color>, draw: impl FnOnce() -> T) -> T {
    blend_ink(ink.map(|ink| (ink, 1.0)), draw)
}

pub fn blend_ink<T>(ink: Option<(Color, f32)>, draw: impl FnOnce() -> T) -> T {
    let Some(ink) = ink else { return draw() };
    let outer = INK.replace(Some(ink));
    let drawn = draw();
    INK.set(outer);
    drawn
}

pub fn faded(color: Color) -> Color {
    Color { a: color.a * OPACITY.get(), ..color }
}

// Blending happens in linear light, so light ink at the panel's opacity would outlast the dark panel behind it.
fn faded_ink(color: Color) -> Color {
    let opacity = OPACITY.get();
    Color { a: color.a * opacity * opacity, ..color }
}

pub fn ink(color: Color) -> Color {
    faded_ink(match INK.get() {
        Some((ink, amount)) => mix(color, ink, amount),
        None => color,
    })
}

pub fn mix(from: Color, to: Color, t: f32) -> Color {
    Color { r: from.r + (to.r - from.r) * t, g: from.g + (to.g - from.g) * t, b: from.b + (to.b - from.b) * t, a: from.a + (to.a - from.a) * t }
}

pub fn tinted(color: Color) -> impl Fn(&Theme) -> text::Style {
    move |_theme| text::Style { color: Some(ink(color)) }
}

const fn hex(rgb: u32) -> Color {
    Color::from_rgb(((rgb >> 16) & 0xFF) as f32 / 255.0, ((rgb >> 8) & 0xFF) as f32 / 255.0, (rgb & 0xFF) as f32 / 255.0)
}

pub const FONT_REGULAR: Font = Font { family: Family::Name("Outfit"), weight: Weight::Normal, ..Font::DEFAULT };
pub const FONT_MEDIUM: Font = Font { family: Family::Name("Outfit"), weight: Weight::Medium, ..Font::DEFAULT };
pub const FONT_SEMIBOLD: Font = Font { family: Family::Name("Outfit"), weight: Weight::Semibold, ..Font::DEFAULT };

pub const ZINC_950: Color = hex(0x09090B);
pub const ZINC_900: Color = hex(0x18181B);
pub const ZINC_800: Color = hex(0x27272A);
pub const ZINC_700: Color = hex(0x3F3F46);
pub const ZINC_600: Color = hex(0x52525B);
pub const ZINC_400: Color = hex(0xA1A1AA);
pub const ZINC_200: Color = hex(0xE4E4E7);
pub const ZINC_50: Color = hex(0xFAFAFA);
pub const SWITCH_OFF_HOVER: Color = ZINC_600;
pub const KNOB_OFF: Color = ZINC_400;
pub const CLOSE_RED: Color = hex(0xC42B1C);
pub const DANGER_FILL: Color = hex(0x3B0D0D);
pub const DANGER_HOVER: Color = hex(0x521414);
pub const DANGER_INK: Color = hex(0xFCA5A5);

pub const TEXT_SECONDARY: Color = Color::from_rgba(0.980, 0.980, 0.980, 0.72);
pub const TEXT_DISABLED: Color = Color::from_rgba(0.980, 0.980, 0.980, 0.38);
// Opaque on purpose: tiny-skia redraws a hovered area over lines on its edge without clearing them, so see-through ones brighten.
pub const EDGE: Color = ZINC_800;

pub const CONTROL_RADIUS: f32 = 6.0;
pub const TILE_RADIUS: f32 = 9.0;
pub const PANEL_RADIUS: f32 = 12.0;
pub const MODAL_RADIUS: f32 = 28.0;
pub const PILL_RADIUS: f32 = 999.0;

#[derive(Clone, Copy)]
pub struct Look {
    pub fill: Color,
    pub edge: Color,
    pub edge_width: f32,
    pub radius: f32,
    pub ink: Option<Color>,
}

impl Look {
    const fn filled(fill: Color, radius: f32) -> Self {
        Self { fill, edge: Color::TRANSPARENT, edge_width: 0.0, radius, ink: None }
    }
}

pub const PRIMARY: Look = Look::filled(ZINC_50, PILL_RADIUS);
pub const PRIMARY_HOVER: Look = Look::filled(ZINC_200, PILL_RADIUS);
pub const WINDOW_CONTROL: Look = Look::filled(Color { a: 0.0, ..ZINC_800 }, PILL_RADIUS);
pub const WINDOW_CONTROL_HOVER: Look = Look::filled(ZINC_800, PILL_RADIUS);
pub const CLOSE: Look = Look { ink: Some(TEXT_SECONDARY), ..Look::filled(Color { a: 0.0, ..CLOSE_RED }, PILL_RADIUS) };
pub const CLOSE_HOVER: Look = Look { ink: Some(ZINC_50), ..Look::filled(CLOSE_RED, PILL_RADIUS) };
pub const QUIET: Look = Look::filled(ZINC_800, CONTROL_RADIUS);
pub const QUIET_HOVER: Look = Look::filled(ZINC_700, CONTROL_RADIUS);
pub const ROUND: Look = Look::filled(ZINC_800, PILL_RADIUS);
pub const ROUND_HOVER: Look = Look::filled(ZINC_700, PILL_RADIUS);
pub const OPTION: Look = Look::filled(ZINC_800, PILL_RADIUS);
pub const OPTION_HOVER: Look = Look::filled(ZINC_700, PILL_RADIUS);
pub const CHOSEN: Look = Look { ink: Some(ZINC_950), ..Look::filled(ZINC_200, PILL_RADIUS) };
pub const CHOSEN_HOVER: Look = Look { ink: Some(ZINC_950), ..Look::filled(ZINC_50, PILL_RADIUS) };
pub const CHOSEN_DIM: Look = Look { ink: Some(ZINC_950), ..Look::filled(ZINC_600, PILL_RADIUS) };
pub const DANGER: Look = Look { ink: Some(DANGER_INK), ..Look::filled(DANGER_FILL, PILL_RADIUS) };
pub const DANGER_HOVER_LOOK: Look = Look { ink: Some(DANGER_INK), ..Look::filled(DANGER_HOVER, PILL_RADIUS) };
pub const SMALL: Look = Look::filled(ZINC_700, PILL_RADIUS);
pub const SMALL_HOVER: Look = Look::filled(ZINC_600, PILL_RADIUS);
pub const SMALL_GHOST: Look = Look::filled(Color { a: 0.0, ..ZINC_700 }, PILL_RADIUS);
pub const ROW: Look = Look::filled(Color { a: 0.0, ..ZINC_50 }, PANEL_RADIUS);
pub const ROW_HOVER: Look = Look::filled(Color { a: 0.05, ..ZINC_50 }, PANEL_RADIUS);
pub const SHARE_WAITING: Look = Look { ink: Some(TEXT_DISABLED), ..Look::filled(ZINC_800, PILL_RADIUS) };
pub const SHARE_READY: Look = Look { ink: Some(ZINC_950), ..PRIMARY };
pub const SHARE_READY_HOVER: Look = Look { ink: Some(ZINC_950), ..PRIMARY_HOVER };
pub const LINK: Look = Look::filled(Color { a: 0.0, ..ZINC_50 }, TILE_RADIUS);
pub const LINK_HOVER: Look = Look::filled(Color { a: 0.05, ..ZINC_50 }, TILE_RADIUS);
pub const PICKED: Look = Look { ink: Some(ZINC_950), ..Look::filled(ZINC_200, PANEL_RADIUS) };
pub const PICKED_HOVER: Look = Look { ink: Some(ZINC_950), ..Look::filled(ZINC_50, PANEL_RADIUS) };

pub fn fill(color: Color, radius: f32) -> impl Fn(&Theme) -> container::Style {
    move |_theme| container::Style {
        background: Some(Background::Color(faded(color))),
        border: Border { radius: border::Radius::from(radius), ..Default::default() },
        ..Default::default()
    }
}

pub fn tile_fill(color: Color) -> impl Fn(&Theme) -> container::Style {
    move |theme| {
        let wash = match INK.get() {
            Some((ink, amount)) => mix(color, Color { a: 0.12, ..ink }, amount),
            None => color,
        };
        fill(wash, TILE_RADIUS)(theme)
    }
}

pub fn panel(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(faded(ZINC_900))),
        border: Border { color: faded(EDGE), width: 1.0, radius: border::Radius::from(PANEL_RADIUS) },
        ..Default::default()
    }
}

fn lift(strength: f32) -> Shadow {
    Shadow { color: faded(Color { a: strength, ..Color::BLACK }), offset: Vector::new(0.0, 6.0), blur_radius: 16.0 }
}

pub fn bar(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(faded(ZINC_900))),
        border: Border { color: faded(ZINC_800), width: 1.0, radius: border::Radius::from(PILL_RADIUS) },
        shadow: lift(0.45),
        ..Default::default()
    }
}

pub fn modal(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(faded(ZINC_900))),
        border: Border { color: faded(ZINC_800), width: 1.0, radius: border::Radius::from(MODAL_RADIUS) },
        shadow: lift(0.5),
        ..Default::default()
    }
}

pub fn field(_theme: &Theme, status: text_input::Status) -> text_input::Style {
    let edge = match status {
        text_input::Status::Focused { .. } => ZINC_200,
        text_input::Status::Hovered => ZINC_600,
        _ => ZINC_700,
    };
    text_input::Style {
        background: Background::Color(faded(ZINC_800)),
        border: Border { color: faded(edge), width: 1.0, radius: border::Radius::from(PILL_RADIUS) },
        icon: faded(TEXT_SECONDARY),
        placeholder: faded(Color::from_rgba(0.980, 0.980, 0.980, 0.5)),
        value: faded(ZINC_50),
        selection: faded(Color { a: 0.3, ..ZINC_200 }),
    }
}

pub fn clean_scroll<'a, Message: 'a>(content: impl Into<iced::Element<'a, Message>>) -> scrollable::Scrollable<'a, Message> {
    scrollable(content).direction(scrollable::Direction::Vertical(scrollable::Scrollbar::new().width(6).scroller_width(4))).style(clean_scrollable)
}

fn clean_scrollable(theme: &Theme, status: scrollable::Status) -> scrollable::Style {
    let mut style = scrollable::default(theme, status);
    let alpha = match status {
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => 0.34,
        _ => 0.14,
    };
    style.vertical_rail.background = None;
    style.vertical_rail.border = Border::default();
    style.vertical_rail.scroller.background = Background::Color(faded(Color::from_rgba(0.980, 0.980, 0.980, alpha)));
    style.vertical_rail.scroller.border = Border { radius: border::Radius::from(PILL_RADIUS), ..Default::default() };
    style
}
