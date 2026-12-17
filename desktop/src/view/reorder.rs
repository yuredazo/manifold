use std::collections::HashMap;
use std::time::Duration;

use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::{self, Tree, tree};
use iced::advanced::{Clipboard, Renderer as _, Shell, Widget, renderer};
use iced::time::Instant;
use iced::{Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector, border, keyboard, mouse, window};

use super::motion::{animations_enabled, ease_out};
use super::theme;

const SLIDE: Duration = Duration::from_millis(200);
const DRAG_SLOP: f32 = 4.0;

pub struct Entry<'a, Message> {
    pub key: String,
    pub row: Element<'a, Message>,
}

pub fn list<'a, Message: 'a>(entries: Vec<Entry<'a, Message>>, on_move: fn(String, usize) -> Message) -> Element<'a, Message> {
    let (keys, rows) = entries.into_iter().map(|entry| (entry.key, entry.row)).unzip();
    Element::new(Reorder { keys, rows, on_move })
}

struct Reorder<'a, Message> {
    keys: Vec<String>,
    rows: Vec<Element<'a, Message>>,
    on_move: fn(String, usize) -> Message,
}

#[derive(Clone, Copy)]
struct Slot {
    top: f32,
    height: f32,
}

impl Slot {
    fn middle(self) -> f32 {
        self.top + self.height / 2.0
    }
}

struct Slide {
    from: f32,
    at: f32,
    since: Option<Instant>,
}

struct Held {
    key: String,
    from: usize,
    pressed_at: f32,
    grip: f32,
    // None until the mouse has moved enough to be a drag and not a click.
    top: Option<f32>,
}

// Positions are measured from the top of the list.
#[derive(Default)]
struct Order {
    given: Vec<String>,
    // Runs ahead of what was given from the drop until the hub answers, so the rows don't jump back in between.
    shown: Vec<String>,
    slots: HashMap<String, Slot>,
    slides: HashMap<String, Slide>,
    held: Option<Held>,
}

impl Order {
    fn give(&mut self, keys: &[String]) {
        if self.given == keys {
            return;
        }
        self.given = keys.to_vec();
        let same_rows = self.shown.len() == keys.len() && keys.iter().all(|key| self.shown.contains(key));
        if self.held.is_some() && same_rows {
            return;
        }
        self.held = None;
        self.shown = keys.to_vec();
        self.slides.retain(|key, _| keys.contains(key));
        self.slots.retain(|key, _| keys.contains(key));
    }

    fn place(&mut self, heights: &HashMap<&str, f32>) -> f32 {
        let mut top = 0.0;
        for key in self.shown.clone() {
            let height = heights.get(key.as_str()).copied().unwrap_or_default();
            let before = self.slots.insert(key.clone(), Slot { top, height });
            if let Some(before) = before.filter(|before| before.top != top && !self.is_dragged(&key)) {
                self.slide(&key, before.top - top);
            }
            top += height;
        }
        top
    }

    fn slide(&mut self, key: &str, by: f32) {
        let at = self.slides.get(key).map_or(0.0, |slide| slide.at) + by;
        self.slides.insert(key.to_string(), Slide { from: at, at, since: None });
    }

    fn step(&mut self, now: Instant) -> bool {
        let still = !animations_enabled();
        self.slides.retain(|_, slide| {
            let since = *slide.since.get_or_insert(now);
            let t = now.saturating_duration_since(since).as_secs_f32() / SLIDE.as_secs_f32();
            slide.at = slide.from * (1.0 - ease_out(t.min(1.0)));
            t < 1.0 && !still
        });
        !self.slides.is_empty()
    }

    fn is_dragged(&self, key: &str) -> bool {
        self.held.as_ref().is_some_and(|held| held.top.is_some() && held.key == key)
    }

    fn dragging(&self) -> bool {
        self.held.as_ref().is_some_and(|held| held.top.is_some())
    }

    fn offset(&self, key: &str) -> f32 {
        let dragged = self.held.as_ref().filter(|held| held.key == key).and_then(|held| held.top).zip(self.slots.get(key));
        match dragged {
            Some((top, slot)) => top - slot.top,
            None => self.slides.get(key).map_or(0.0, |slide| slide.at),
        }
    }

    fn press(&mut self, y: f32) {
        let hit = self.shown.iter().position(|key| self.slots.get(key).is_some_and(|slot| (slot.top..slot.top + slot.height).contains(&y)));
        if let Some(from) = hit.filter(|_| self.shown.len() > 1) {
            let key = self.shown[from].clone();
            let grip = y - self.slots[&key].top;
            self.held = Some(Held { key, from, pressed_at: y, grip, top: None });
        }
    }

    // A neighbour gives way once the dragged row covers half of it.
    fn drag(&mut self, y: f32) -> bool {
        let Some(held) = &mut self.held else { return false };
        if held.top.is_none() && (y - held.pressed_at).abs() < DRAG_SLOP {
            return false;
        }
        let height = self.slots[&held.key].height;
        let end = self.shown.iter().map(|key| self.slots[key].height).sum::<f32>();
        let top = (y - held.grip).clamp(0.0, (end - height).max(0.0));
        held.top = Some(top);
        let key = held.key.clone();
        self.slides.remove(&key);
        let Some(now) = self.shown.iter().position(|shown| *shown == key) else { return false };
        let to = self
            .shown
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != now)
            .filter(|(index, other)| if *index < now { self.slots[*other].middle() <= top } else { self.slots[*other].middle() < top + height })
            .count();
        if to == now {
            return false;
        }
        self.shown.remove(now);
        self.shown.insert(to, key);
        true
    }

    fn release(&mut self) -> Option<(String, usize)> {
        let held = self.held.take()?;
        let top = held.top?;
        self.slide(&held.key, top - self.slots[&held.key].top);
        let to = self.shown.iter().position(|key| *key == held.key)?;
        (to != held.from).then_some((held.key, to))
    }

    fn cancel(&mut self) {
        let Some(held) = self.held.take() else { return };
        if let Some(top) = held.top {
            self.slide(&held.key, top - self.slots[&held.key].top);
            self.shown.retain(|key| *key != held.key);
            self.shown.insert(held.from.min(self.shown.len()), held.key);
        }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for Reorder<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Order>()
    }

    fn state(&self) -> tree::State {
        let mut order = Order::default();
        order.give(&self.keys);
        tree::State::new(order)
    }

    fn children(&self) -> Vec<Tree> {
        self.rows.iter().map(Tree::new).collect()
    }

    fn diff(&self, tree: &mut Tree) {
        tree.state.downcast_mut::<Order>().give(&self.keys);
        tree.diff_children(&self.rows);
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &Renderer, limits: &layout::Limits) -> layout::Node {
        let width = limits.max().width;
        let room = layout::Limits::new(Size::ZERO, Size::new(width, f32::INFINITY));
        let nodes: Vec<layout::Node> = self.rows.iter_mut().zip(&mut tree.children).map(|(row, tree)| row.as_widget_mut().layout(tree, renderer, &room)).collect();
        let heights: HashMap<&str, f32> = self.keys.iter().map(String::as_str).zip(nodes.iter().map(|node| node.size().height)).collect();
        let order = tree.state.downcast_mut::<Order>();
        let height = order.place(&heights);
        let nodes = self.keys.iter().zip(nodes).map(|(key, node)| node.move_to((0.0, order.slots.get(key).map_or(0.0, |slot| slot.top)))).collect();
        layout::Node::with_children(Size::new(width, height), nodes)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &Renderer, operation: &mut dyn widget::Operation) {
        for ((row, tree), layout) in self.rows.iter_mut().zip(&mut tree.children).zip(layout.children()) {
            row.as_widget_mut().operate(tree, layout, renderer, operation);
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
        let order = tree.state.downcast_mut::<Order>();
        // The scroll area takes the cursor away from what it holds once it leaves, and a drag may go past the edge.
        let y = cursor.land().position().map(|position| position.y - layout.bounds().y);
        let inner = if order.dragging() { mouse::Cursor::Unavailable } else { cursor };
        for ((row, tree), layout) in self.rows.iter_mut().zip(&mut tree.children).zip(layout.children()) {
            row.as_widget_mut().update(tree, event, layout, inner, renderer, clipboard, shell, viewport);
        }
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                if order.step(*now) {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) if !shell.is_event_captured() && cursor.is_over(layout.bounds()) => {
                if let Some(y) = y {
                    order.press(y);
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if order.held.is_some() => {
                if y.is_some_and(|y| order.drag(y)) {
                    shell.invalidate_layout();
                }
                if order.dragging() {
                    shell.request_redraw();
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if order.held.is_some() => {
                if let Some((key, to)) = order.release() {
                    shell.publish((self.on_move)(key, to));
                }
                shell.request_redraw();
            }
            Event::Window(window::Event::Unfocused) | Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(keyboard::key::Named::Escape), .. })
                if order.dragging() =>
            {
                order.cancel();
                shell.invalidate_layout();
                shell.request_redraw();
                shell.capture_event();
            }
            _ => {}
        }
    }

    fn mouse_interaction(&self, tree: &Tree, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle, renderer: &Renderer) -> mouse::Interaction {
        if tree.state.downcast_ref::<Order>().dragging() {
            return mouse::Interaction::Grabbing;
        }
        let inside = self
            .rows
            .iter()
            .zip(&tree.children)
            .zip(layout.children())
            .map(|((row, tree), layout)| row.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer))
            .max()
            .unwrap_or_default();
        if inside == mouse::Interaction::default() && self.rows.len() > 1 && cursor.is_over(layout.bounds()) { mouse::Interaction::Grab } else { inside }
    }

    fn draw(&self, tree: &Tree, renderer: &mut Renderer, theme: &Theme, style: &renderer::Style, layout: Layout<'_>, cursor: mouse::Cursor, viewport: &Rectangle) {
        let order = tree.state.downcast_ref::<Order>();
        let cursor = if order.dragging() { mouse::Cursor::Unavailable } else { cursor };
        let mut dragged = None;
        for (((row, key), tree), layout) in self.rows.iter().zip(&self.keys).zip(&tree.children).zip(layout.children()) {
            let offset = Vector::new(0.0, order.offset(key));
            if order.is_dragged(key) {
                dragged = Some((row, tree, layout, offset));
            } else if offset.y == 0.0 {
                row.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
            } else {
                renderer.with_translation(offset, |renderer| row.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport));
            }
        }
        let Some((row, tree, layout, offset)) = dragged else { return };
        // A layer of its own, because iced draws every fill of a layer before its words.
        renderer.with_layer(*viewport, |renderer| {
            renderer.with_translation(offset, |renderer| {
                let lifted = renderer::Quad { bounds: layout.bounds(), border: border::rounded(theme::PANEL_RADIUS), ..Default::default() };
                renderer.fill_quad(lifted, theme::faded(theme::ZINC_800));
                row.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn order() -> Order {
        let mut order = Order::default();
        order.give(&["a", "b", "c"].map(String::from));
        place(&mut order);
        order
    }

    fn place(order: &mut Order) {
        order.place(&HashMap::from([("a", 50.0), ("b", 50.0), ("c", 50.0)]));
    }

    #[test]
    fn a_row_dropped_lower_moves_there() {
        let mut order = order();
        order.press(10.0);
        assert!(!order.drag(30.0), "b is not half covered yet");
        assert!(order.drag(40.0));
        place(&mut order);
        assert_eq!(order.shown, ["b", "a", "c"]);
        assert_eq!(order.offset("a"), 30.0 - 50.0);
        assert_eq!(order.offset("b"), 50.0, "b starts its slide from where it was");
        assert_eq!(order.release(), Some(("a".into(), 1)));
    }

    #[test]
    fn a_row_can_go_up_and_never_leaves_the_list() {
        let mut order = order();
        order.press(120.0);
        assert!(order.drag(-500.0));
        place(&mut order);
        assert_eq!(order.shown, ["c", "a", "b"]);
        assert_eq!(order.offset("c"), 0.0);
        assert_eq!(order.release(), Some(("c".into(), 0)));
    }

    #[test]
    fn a_click_is_not_a_drag() {
        let mut order = order();
        order.press(10.0);
        order.drag(12.0);
        assert!(!order.dragging());
        assert_eq!(order.release(), None);
    }

    #[test]
    fn a_dropped_row_stays_until_the_hub_answers() {
        let mut order = order();
        order.press(10.0);
        order.drag(500.0);
        place(&mut order);
        order.release();
        order.give(&["a", "b", "c"].map(String::from));
        assert_eq!(order.shown, ["b", "c", "a"]);
        order.give(&["b", "c", "a"].map(String::from));
        assert_eq!(order.shown, ["b", "c", "a"]);
    }

    #[test]
    fn a_cancelled_drag_puts_the_row_back() {
        let mut order = order();
        order.press(10.0);
        order.drag(500.0);
        place(&mut order);
        order.cancel();
        assert_eq!(order.shown, ["a", "b", "c"]);
    }

    #[test]
    fn a_share_that_goes_away_ends_the_drag() {
        let mut order = order();
        order.press(10.0);
        order.drag(500.0);
        order.give(&["b", "c"].map(String::from));
        assert!(!order.dragging());
        assert_eq!(order.shown, ["b", "c"]);
    }
}
