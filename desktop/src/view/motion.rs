use std::time::Duration;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{self, Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, overlay, renderer};
use iced::time::Instant;
use iced::{Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, border, mouse, window};

use super::theme::{self, mix};

const PAGE_IN: Duration = Duration::from_millis(280);
const PAGE_OUT: Duration = Duration::from_millis(200);
const PAGE_SHIFT: f32 = 24.0;
const HOVER_IN: Duration = Duration::from_millis(160);
const HOVER_OUT: Duration = Duration::from_millis(240);
const PILL_SLIDE: Duration = Duration::from_millis(300);
const SWITCH_SLIDE: Duration = Duration::from_millis(200);
const GROW: Duration = Duration::from_millis(280);

pub fn animations_enabled() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW};
    let mut enabled = windows::core::BOOL(1);
    let read = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut enabled).cast()), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    read.is_err() || enabled.as_bool()
}

pub fn ease_out(t: f32) -> f32 {
    1.0 - (1.0 - t).powi(4)
}

// Material's standard curve, cubic-bezier(0.4, 0, 0.2, 1), which Compose's tween uses by default.
fn standard(t: f32) -> f32 {
    let bezier = |s: f32, a: f32, b: f32| 3.0 * a * s * (1.0 - s) * (1.0 - s) + 3.0 * b * s * s * (1.0 - s) + s * s * s;
    let (mut low, mut high) = (0.0f32, 1.0f32);
    for _ in 0..24 {
        let middle = (low + high) / 2.0;
        if bezier(middle, 0.4, 0.2) < t { low = middle } else { high = middle }
    }
    bezier((low + high) / 2.0, 0.0, 1.0)
}

fn ease_in_out(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

#[derive(Default)]
struct Fade {
    on: bool,
    from: f32,
    at: f32,
    since: Option<Instant>,
}

impl Fade {
    fn snap(&mut self, on: bool) {
        *self = Self { on, from: f32::from(u8::from(on)), at: f32::from(u8::from(on)), since: None };
    }

    fn set(&mut self, on: bool) -> bool {
        if on == self.on {
            return false;
        }
        *self = Self { on, from: self.at, at: self.at, since: None };
        true
    }

    fn step(&mut self, now: Instant, duration: Duration, curve: fn(f32) -> f32) -> bool {
        let target = f32::from(u8::from(self.on));
        if self.at == target {
            return false;
        }
        if !animations_enabled() {
            self.at = target;
            return false;
        }
        let since = *self.since.get_or_insert(now);
        let t = (now.saturating_duration_since(since).as_secs_f32() / duration.as_secs_f32()).min(1.0);
        self.at = self.from + (target - self.from) * curve(t);
        t < 1.0
    }

    fn step_hover(&mut self, now: Instant) -> bool {
        self.step(now, if self.on { HOVER_IN } else { HOVER_OUT }, ease_out)
    }
}

fn hover_changed<Message>(fade: &mut Fade, event: &Event, over: bool, shell: &mut Shell<'_, Message>) {
    match event {
        Event::Mouse(_) | Event::Window(window::Event::Unfocused) => {
            if fade.set(over) {
                shell.request_redraw();
            }
        }
        // iced keeps widget state by position when the view changes, so a control can inherit another's hover under a still cursor.
        Event::Window(window::Event::RedrawRequested(_)) if over != fade.on => fade.snap(over),
        _ => {}
    }
}

pub fn hover_surface<'a, Message: 'a>(content: impl Into<Element<'a, Message>>, rest: theme::Look, hover: theme::Look) -> Element<'a, Message> {
    Element::new(Surface { content: content.into(), rest, hover, chosen: None })
}

pub fn choice_surface<'a, Message: 'a>(content: impl Into<Element<'a, Message>>, chosen: bool, looks: [theme::Look; 4]) -> Element<'a, Message> {
    let [rest, hover, chosen_rest, chosen_hover] = looks;
    Element::new(Surface { content: content.into(), rest, hover, chosen: Some((chosen, chosen_rest, chosen_hover)) })
}

struct Surface<'a, Message> {
    content: Element<'a, Message>,
    rest: theme::Look,
    hover: theme::Look,
    chosen: Option<(bool, theme::Look, theme::Look)>,
}

#[derive(Default)]
struct SurfaceState {
    hover: Fade,
    chosen: Fade,
}

impl<Message> Widget<Message, Theme, Renderer> for Surface<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SurfaceState>()
    }

    fn state(&self) -> tree::State {
        let mut state = SurfaceState::default();
        state.chosen.snap(self.chosen.is_some_and(|(chosen, ..)| chosen));
        tree::State::new(state)
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn widget::Operation) {
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<SurfaceState>();
        hover_changed(&mut state.hover, event, cursor.is_over(layout.bounds()), shell);
        if state.chosen.set(self.chosen.is_some_and(|(chosen, ..)| chosen)) {
            shell.request_redraw();
        }
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let hovering = state.hover.step_hover(*now);
            let choosing = state.chosen.step(*now, HOVER_OUT, ease_out);
            if hovering || choosing {
                shell.request_redraw();
            }
        }
        self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let state = tree.state.downcast_ref::<SurfaceState>();
        let (h, c) = (state.hover.at, state.chosen.at);
        let mut fill = mix(self.rest.fill, self.hover.fill, h);
        let mut edge = mix(self.rest.edge, self.hover.edge, h);
        let mut ink = self.rest.ink.zip(self.hover.ink).map(|(rest, hover)| (mix(rest, hover, h), 1.0));
        if let Some((_, rest, hover)) = &self.chosen {
            fill = mix(fill, mix(rest.fill, hover.fill, h), c);
            edge = mix(edge, mix(rest.edge, hover.edge, h), c);
            if let Some(chosen) = rest.ink.zip(hover.ink).map(|(rest, hover)| mix(rest, hover, h)) {
                ink = Some(match ink {
                    Some((base, _)) => (mix(base, chosen, c), 1.0),
                    None => (chosen, c),
                });
            }
        }
        renderer.fill_quad(
            renderer::Quad {
                bounds: layout.bounds(),
                border: iced::Border { color: theme::faded(edge), width: self.rest.edge_width, radius: self.rest.radius.into() },
                ..Default::default()
            },
            theme::faded(fill),
        );
        theme::blend_ink(ink, || self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport));
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

pub fn page<'a, Message: Clone + 'a>(content: impl Into<Element<'a, Message>>, key: usize, forward: bool, moving: bool) -> Element<'a, Message> {
    Element::new(Page { content: content.into(), key, forward, moving, leaving: None })
}

pub fn leaving<'a, Message: Clone + 'a>(content: impl Into<Element<'a, Message>>, key: usize, forward: bool, gone: Message) -> Element<'a, Message> {
    Element::new(Page { content: content.into(), key, forward, moving: true, leaving: Some(gone) })
}

struct Page<'a, Message> {
    content: Element<'a, Message>,
    key: usize,
    forward: bool,
    moving: bool,
    leaving: Option<Message>,
}

#[derive(Default)]
struct PageState {
    role: Option<(usize, bool)>,
    since: Option<Instant>,
    done: f32,
}

impl<Message> Page<'_, Message> {
    fn role(&self) -> (usize, bool) {
        (self.key, self.leaving.is_some())
    }

    // Both pages run on the entering page's clock, so the old one stays in the view until the new one has arrived and
    // nothing snaps when it is dropped.
    fn placement(&self, done: f32) -> (f32, f32) {
        let t = if self.leaving.is_some() { (done * PAGE_IN.as_secs_f32() / PAGE_OUT.as_secs_f32()).min(1.0) } else { done };
        let eased = standard(t);
        let away = if self.leaving.is_some() { eased } else { 1.0 - eased };
        let side = if self.forward == self.leaving.is_some() { -1.0 } else { 1.0 };
        (1.0 - away, side * PAGE_SHIFT * away)
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for Page<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<PageState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(PageState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn widget::Operation) {
        if self.leaving.is_none() {
            self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<PageState>();
            if state.role != Some(self.role()) {
                let still = state.role.is_none() && !self.moving;
                *state = PageState { role: Some(self.role()), since: None, done: if still || !animations_enabled() { 1.0 } else { 0.0 } };
            }
            if state.done < 1.0 {
                let since = *state.since.get_or_insert(*now);
                state.done = (now.saturating_duration_since(since).as_secs_f32() / PAGE_IN.as_secs_f32()).min(1.0);
                shell.request_redraw();
            } else if let Some(gone) = &self.leaving {
                shell.publish(gone.clone());
            }
        }
        if self.leaving.is_none() {
            self.content.as_widget_mut().update(&mut tree.children[0], event, layout, cursor, renderer, clipboard, shell, viewport);
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        if self.leaving.is_some() {
            return mouse::Interaction::None;
        }
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let state = tree.state.downcast_ref::<PageState>();
        let done = if state.role == Some(self.role()) { state.done } else { 0.0 };
        let draw = |renderer: &mut Renderer| self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
        if done >= 1.0 && self.leaving.is_none() {
            draw(renderer);
            return;
        }
        let (opacity, shift) = self.placement(done);
        if opacity <= 0.0 {
            return;
        }
        renderer.with_layer(layout.bounds(), |renderer| {
            renderer.with_translation(Vector::new(shift, 0.0), |renderer| theme::with_opacity(opacity, || draw(renderer)));
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        if self.leaving.is_some() {
            return None;
        }
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

pub fn grow<'a, Message: 'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    Element::new(Grow { content: content.into() })
}

struct Grow<'a, Message> {
    content: Element<'a, Message>,
}

#[derive(Default)]
struct GrowState {
    shown: Option<f32>,
    from: f32,
    target: f32,
    since: Option<Instant>,
}

impl<Message> Widget<Message, Theme, Renderer> for Grow<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<GrowState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(GrowState::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let node = self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
        let natural = node.size().height;
        let state = tree.state.downcast_mut::<GrowState>();
        let shown = *state.shown.get_or_insert(natural);
        if natural != state.target {
            *state = GrowState { shown: Some(shown), from: shown, target: natural, since: None };
        }
        layout::Node::with_children(Size::new(node.size().width, shown), vec![node])
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn widget::Operation) {
        let child = layout.children().next().unwrap_or(layout);
        self.content.as_widget_mut().operate(&mut tree.children[0], child, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<GrowState>();
            if let Some(shown) = state.shown
                && shown != state.target
            {
                let t = if animations_enabled() {
                    let since = *state.since.get_or_insert(*now);
                    (now.saturating_duration_since(since).as_secs_f32() / GROW.as_secs_f32()).min(1.0)
                } else {
                    1.0
                };
                state.shown = Some(if t < 1.0 { state.from + (state.target - state.from) * ease_in_out(t) } else { state.target });
                shell.invalidate_layout();
                shell.request_redraw();
            }
        }
        let child = layout.children().next().unwrap_or(layout);
        self.content.as_widget_mut().update(&mut tree.children[0], event, child, cursor, renderer, clipboard, shell, viewport);
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        let child = layout.children().next().unwrap_or(layout);
        self.content.as_widget().mouse_interaction(&tree.children[0], child, cursor, viewport, renderer)
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let child = layout.children().next().unwrap_or(layout);
        let Some(visible) = layout.bounds().intersection(viewport) else { return };
        renderer.with_layer(visible, |renderer| self.content.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, &visible));
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child = layout.children().next().unwrap_or(layout);
        self.content.as_widget_mut().overlay(&mut tree.children[0], child, renderer, viewport, translation)
    }
}

pub fn tabs<'a, Message: 'a>(labels: Vec<Element<'a, Message>>, active: usize, on_select: fn(usize) -> Message) -> Element<'a, Message> {
    Element::new(Tabs { labels, active, on_select })
}

struct Tabs<'a, Message> {
    labels: Vec<Element<'a, Message>>,
    active: usize,
    on_select: fn(usize) -> Message,
}

#[derive(Default)]
struct TabsState {
    target: Option<usize>,
    from: f32,
    at: f32,
    since: Option<Instant>,
    hover: Vec<Fade>,
}

impl<Message> Tabs<'_, Message> {
    fn cell(&self, bounds: Rectangle, at: f32) -> Rectangle {
        let width = bounds.width / self.labels.len() as f32;
        Rectangle { x: bounds.x + width * at, width, ..bounds }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Tabs<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<TabsState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(TabsState::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.labels.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(&self.labels);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let size = limits.max();
        let width = size.width / self.labels.len() as f32;
        let children = self
            .labels
            .iter_mut()
            .zip(&mut tree.children)
            .enumerate()
            .map(|(index, (label, tree))| {
                let cell = layout::Limits::new(Size::ZERO, Size::new(width, size.height));
                label.as_widget_mut().layout(tree, renderer, &cell).move_to((width * index as f32, 0.0))
            })
            .collect();
        layout::Node::with_children(size, children)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let count = self.labels.len();
        let state = tree.state.downcast_mut::<TabsState>();
        state.hover.resize_with(count, Fade::default);
        for (index, fade) in state.hover.iter_mut().enumerate() {
            let over = cursor.is_over(Rectangle { x: bounds.x + bounds.width / count as f32 * index as f32, width: bounds.width / count as f32, ..bounds });
            hover_changed(fade, event, over, shell);
        }
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(position) = cursor.position_over(bounds) {
                    let index = (((position.x - bounds.x) / bounds.width * count as f32) as usize).min(count - 1);
                    shell.publish((self.on_select)(index));
                    shell.capture_event();
                }
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                let target = self.active as f32;
                if state.target != Some(self.active) {
                    let first = state.target.is_none() || !animations_enabled();
                    state.target = Some(self.active);
                    state.from = if first { target } else { state.at };
                    state.at = state.from;
                    state.since = None;
                }
                let mut moving = false;
                if state.at != target {
                    let since = *state.since.get_or_insert(*now);
                    let t = (now.saturating_duration_since(since).as_secs_f32() / PILL_SLIDE.as_secs_f32()).min(1.0);
                    state.at = state.from + (target - state.from) * ease_in_out(t);
                    moving = t < 1.0;
                }
                for fade in &mut state.hover {
                    moving |= fade.step_hover(*now);
                }
                if moving {
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(&self, _tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &Renderer) -> mouse::Interaction {
        if cursor.is_over(layout.bounds()) { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let state = tree.state.downcast_ref::<TabsState>();
        let bounds = layout.bounds();
        let at = if state.target.is_some() { state.at } else { self.active as f32 };
        for (index, fade) in state.hover.iter().enumerate().filter(|(index, fade)| fade.at > 0.0 && *index != self.active) {
            renderer.fill_quad(
                renderer::Quad { bounds: self.cell(bounds, index as f32), border: border::rounded(theme::PILL_RADIUS), ..Default::default() },
                theme::faded(Color { a: 0.06 * fade.at, ..theme::ZINC_50 }),
            );
        }
        let pill = self.cell(bounds, at);
        renderer.fill_quad(renderer::Quad { bounds: pill, border: border::rounded(theme::PILL_RADIUS), ..Default::default() }, theme::faded(theme::ZINC_200));
        for (index, ((label, tree), layout)) in self.labels.iter().zip(&tree.children).zip(layout.children()).enumerate() {
            let covered = (1.0 - (at - index as f32).abs()).clamp(0.0, 1.0);
            theme::with_ink(Some(mix(theme::TEXT_SECONDARY, theme::ZINC_950, covered)), || label.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport));
        }
    }
}

pub fn switch<'a, Message: 'a>(value: bool, on_toggle: impl Fn(bool) -> Message + 'a) -> Element<'a, Message> {
    Element::new(Switch { value, on_toggle: Some(Box::new(on_toggle)) })
}

pub fn switch_disabled<'a, Message: 'a>(value: bool) -> Element<'a, Message> {
    Element::new(Switch { value, on_toggle: None })
}

struct Switch<'a, Message> {
    value: bool,
    on_toggle: Option<Box<dyn Fn(bool) -> Message + 'a>>,
}

#[derive(Default)]
struct SwitchState {
    started: bool,
    hover: Fade,
    on: Fade,
}

const SWITCH_WIDTH: f32 = 40.0;
const SWITCH_HEIGHT: f32 = 24.0;
const KNOB_INSET: f32 = 3.0;

impl<Message> Widget<Message, Theme, Renderer> for Switch<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<SwitchState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(SwitchState::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(SWITCH_WIDTH), Length::Fixed(SWITCH_HEIGHT))
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, _limits: &layout::Limits) -> layout::Node {
        layout::Node::new(Size::new(SWITCH_WIDTH, SWITCH_HEIGHT))
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<SwitchState>();
        hover_changed(&mut state.hover, event, self.on_toggle.is_some() && cursor.is_over(layout.bounds()), shell);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if cursor.is_over(layout.bounds()) => {
                if let Some(on_toggle) = &self.on_toggle {
                    shell.publish(on_toggle(!self.value));
                    shell.capture_event();
                }
            }
            Event::Window(window::Event::RedrawRequested(now)) => {
                if !state.started {
                    state.started = true;
                    state.on.snap(self.value);
                }
                state.on.set(self.value);
                let hovering = state.hover.step_hover(*now);
                let sliding = state.on.step(*now, SWITCH_SLIDE, ease_in_out);
                if hovering || sliding {
                    shell.request_redraw();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(&self, _tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, _viewport: &Rectangle, _renderer: &Renderer) -> mouse::Interaction {
        if self.on_toggle.is_some() && cursor.is_over(layout.bounds()) { mouse::Interaction::Pointer } else { mouse::Interaction::default() }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, _theme: &Theme, _style: &renderer::Style, layout: Layout<'_>, _cursor: mouse::Cursor, _viewport: &Rectangle) {
        let state = tree.state.downcast_ref::<SwitchState>();
        let on = if state.started { state.on.at } else { f32::from(u8::from(self.value)) };
        let hover = state.hover.at;
        let track = mix(mix(theme::ZINC_700, theme::SWITCH_OFF_HOVER, hover), mix(theme::ZINC_200, theme::ZINC_50, hover), on);
        let knob = mix(theme::KNOB_OFF, theme::ZINC_950, on);
        let dim = if self.on_toggle.is_some() { 1.0 } else { 0.4 };
        let bounds = layout.bounds();
        renderer.fill_quad(renderer::Quad { bounds, border: border::rounded(SWITCH_HEIGHT / 2.0), ..Default::default() }, theme::faded(Color { a: dim, ..track }));
        let side = SWITCH_HEIGHT - 2.0 * KNOB_INSET;
        let knob_bounds = Rectangle { x: bounds.x + KNOB_INSET + on * (SWITCH_WIDTH - SWITCH_HEIGHT), y: bounds.y + KNOB_INSET, width: side, height: side };
        renderer.fill_quad(renderer::Quad { bounds: knob_bounds, border: border::rounded(side / 2.0), ..Default::default() }, theme::faded(Color { a: dim, ..knob }));
    }
}

const MODAL_OPEN: Duration = Duration::from_millis(250);
const MODAL_CLOSE: Duration = Duration::from_millis(167);
const MODAL_RISE: f32 = 16.0;
const SCRIM: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.5);

pub fn modal_host<'a, Message: Clone + 'a>(dialog: Option<Element<'a, Message>>, open: bool, dismiss: Option<Message>, left: Message) -> Element<'a, Message> {
    Element::new(ModalHost { dialog, open, dismiss, left })
}

struct ModalHost<'a, Message> {
    dialog: Option<Element<'a, Message>>,
    open: bool,
    dismiss: Option<Message>,
    left: Message,
}

fn panel_bounds(layout: Layout<'_>) -> Rectangle {
    let full = layout.bounds();
    let mut node = layout;
    loop {
        if node.bounds() != full {
            return node.bounds();
        }
        let mut children = node.children();
        match (children.next(), children.next()) {
            (Some(only), None) => node = only,
            _ => return node.bounds(),
        }
    }
}

impl<Message: Clone> Widget<Message, Theme, Renderer> for ModalHost<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Fade>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Fade::default())
    }

    fn children(&self) -> Vec<Tree> {
        self.dialog.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(self.dialog.as_slice());
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        match &mut self.dialog {
            Some(dialog) => {
                let child = dialog.as_widget_mut().layout(&mut tree.children[0], renderer, limits);
                layout::Node::with_children(limits.max(), vec![child])
            }
            None => layout::Node::new(limits.max()),
        }
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn widget::Operation) {
        if let (Some(dialog), Some(child)) = (&mut self.dialog, layout.children().next()) {
            dialog.as_widget_mut().operate(&mut tree.children[0], child, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let fade = tree.state.downcast_mut::<Fade>();
            let shown = self.dialog.is_some() && self.open;
            if fade.set(shown) {
                shell.request_redraw();
            }
            if fade.step(*now, if shown { MODAL_OPEN } else { MODAL_CLOSE }, ease_out) {
                shell.request_redraw();
            } else if !shown && self.dialog.is_some() {
                shell.publish(self.left.clone());
            }
        }
        if !self.open {
            return;
        }
        if let (Some(dialog), Some(child)) = (&mut self.dialog, layout.children().next()) {
            if let Event::Mouse(mouse::Event::ButtonPressed(_)) = event
                && !cursor.is_over(panel_bounds(child))
            {
                if let Some(dismiss) = &self.dismiss {
                    shell.publish(dismiss.clone());
                }
                shell.capture_event();
                return;
            }
            dialog.as_widget_mut().update(&mut tree.children[0], event, child, cursor, renderer, clipboard, shell, viewport);
            if matches!(event, Event::Mouse(_)) {
                shell.capture_event();
            }
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        match (&self.dialog, layout.children().next()) {
            (Some(dialog), Some(child)) if self.open => dialog.as_widget().mouse_interaction(&tree.children[0], child, cursor, viewport, renderer),
            _ => mouse::Interaction::default(),
        }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let shown = tree.state.downcast_ref::<Fade>().at;
        let (Some(dialog), Some(child)) = (&self.dialog, layout.children().next()) else { return };
        if shown <= 0.0 {
            return;
        }
        renderer.with_layer(layout.bounds(), |renderer| {
            renderer.fill_quad(renderer::Quad { bounds: layout.bounds(), ..Default::default() }, Color { a: SCRIM.a * shown, ..SCRIM });
            renderer.with_translation(Vector::new(0.0, MODAL_RISE * (1.0 - shown)), |renderer| {
                theme::with_opacity(shown, || dialog.as_widget().draw(&tree.children[0], renderer, theme, style, child, cursor, viewport));
            });
        });
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        let child = layout.children().next()?;
        self.dialog.as_mut()?.as_widget_mut().overlay(&mut tree.children[0], child, renderer, viewport, translation)
    }
}
