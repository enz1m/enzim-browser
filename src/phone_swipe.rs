//! A horizontal finger swipe over a bar (the phone's bottom bar: swipe to the next or previous
//! tab, as on Chrome for Android). Taps go through to the bar's buttons; a finger that travels
//! sideways far enough reports the swipe instead, and its lift is kept from the button under it.
//!
//! Transparent like `enzui_widgets::swallow_press`: the bar's own tree is the child's. The one
//! finger it follows is kept per thread (one bottom bar per window).

use iced::advanced::widget::{Operation, Tree};
use iced::advanced::{Layout, Shell, Widget, layout, mouse, overlay, renderer};
use iced::{Element, Event, Length, Point, Rectangle, Size, Vector, touch};

/// How far sideways a finger travels for a swipe, and how far it may stray vertically first.
const TRAVEL: f32 = 56.0;
const STRAY: f32 = 36.0;

thread_local! {
    /// (finger, where it went down, whether it is travelling sideways, the owning bar's bounds:
    /// several bars share this, the one the finger went down on answers it)
    static DOWN: std::cell::Cell<Option<(touch::Finger, Point, bool, Rectangle)>> =
        const { std::cell::Cell::new(None) };
}

pub(crate) struct SwipeBar<'a, Message> {
    child: Element<'a, Message>,
    /// `true`: swiped right-to-left (the next tab); `false`: left-to-right.
    on_swipe: Box<dyn Fn(bool) -> Message + 'a>,
}

pub(crate) fn swipe_bar<'a, Message: 'a>(
    child: impl Into<Element<'a, Message>>,
    on_swipe: impl Fn(bool) -> Message + 'a,
) -> Element<'a, Message> {
    Element::new(SwipeBar {
        child: child.into(),
        on_swipe: Box::new(on_swipe),
    })
}

impl<Message> Widget<Message, iced::Theme, iced::Renderer> for SwipeBar<'_, Message> {
    fn tag(&self) -> iced::advanced::widget::tree::Tag {
        self.child.as_widget().tag()
    }
    fn state(&self) -> iced::advanced::widget::tree::State {
        self.child.as_widget().state()
    }
    fn diff(&mut self, tree: &mut Tree) {
        self.child.as_widget_mut().diff(tree);
    }
    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }
    fn layout(&mut self, tree: &mut Tree, renderer: &iced::Renderer, limits: &layout::Limits) {
        self.child.as_widget_mut().layout(tree, renderer, limits);
    }
    fn frame_interest(&self, tree: &Tree) -> bool {
        enzui_widgets::frame_routing::interest_transparent(&self.child, tree)
    }
    fn update_frame(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        enzui_widgets::frame_routing::forward_frame_transparent(
            &mut self.child,
            tree,
            event,
            layout,
            cursor,
            renderer,
            shell,
            viewport,
        );
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let mine = |owner: Rectangle| owner == bounds;
        match event {
            // Inside a scroll view the bounds are in content space, and so are the finger's
            // positions the scroll view hands on (and the cursor).
            Event::Touch(touch::Event::FingerPressed { id, position })
                if bounds.contains(cursor.position().unwrap_or(*position)) =>
            {
                DOWN.set(Some((*id, *position, false, bounds)));
            }
            Event::Touch(touch::Event::FingerMoved { id, position }) => {
                if let Some((finger, from, sideways, owner)) = DOWN.get()
                    && finger == *id
                    && mine(owner)
                {
                    let (dx, dy) = (position.x - from.x, position.y - from.y);
                    if !sideways && dy.abs() > STRAY {
                        DOWN.set(None);
                    } else if dx.abs() > TRAVEL / 2.0 {
                        DOWN.set(Some((finger, from, true, owner)));
                    }
                }
            }
            Event::Touch(touch::Event::FingerLifted { id, position }) => {
                if let Some((finger, from, sideways, owner)) = DOWN.get()
                    && finger == *id
                    && mine(owner)
                {
                    DOWN.set(None);
                    let dx = position.x - from.x;
                    if sideways && dx.abs() > TRAVEL {
                        shell.publish((self.on_swipe)(dx < 0.0));
                        shell.capture_event();
                        return;
                    }
                }
            }
            Event::Touch(touch::Event::FingerLost { .. }) => {
                if DOWN.get().is_some_and(|(.., owner)| mine(owner)) {
                    DOWN.set(None);
                }
            }
            _ => {}
        }
        self.child
            .as_widget_mut()
            .update(tree, event, layout, cursor, renderer, shell, viewport);
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        self.child
            .as_widget()
            .mouse_interaction(tree, layout, cursor, viewport, renderer)
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &renderer::Style,
        layout: Layout,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.child
            .as_widget()
            .draw(tree, renderer, theme, style, layout, cursor, viewport);
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
        operation: &mut dyn Operation,
    ) {
        self.child
            .as_widget_mut()
            .operate(tree, layout, viewport, renderer, operation);
    }
    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout,
        renderer: &iced::Renderer,
        viewport: &Rectangle,
        translation: Vector,
        window: Size,
    ) -> Vec<overlay::Element<'b, Message, iced::Theme, iced::Renderer>> {
        self.child
            .as_widget_mut()
            .overlay(tree, layout, renderer, viewport, translation, window)
    }
}
