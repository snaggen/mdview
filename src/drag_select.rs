//! Word- and line-wise drag selection for iced's text editor.
//!
//! iced's `text_editor` selects a word on double-click and a line on triple-click,
//! but only turns mouse movement into [`Action::Drag`] when the button went down as a
//! single click. Dragging after a double- or triple-click therefore does nothing,
//! where desktop editors extend the selection word by word or line by line.
//! cosmic-text already extends a word or line selection on drag, so [`DragSelect`]
//! only has to send the drags the editor leaves out.

use cosmic::iced::advanced::mouse::{self, click};
use cosmic::iced::advanced::widget::{Operation, Tree, tree};
use cosmic::iced::advanced::{Clipboard, Layout, Shell, Widget, layout, overlay, renderer};
use cosmic::iced::widget::text_editor::Action;
use cosmic::iced::{Event, Length, Padding, Point, Rectangle, Size, Vector};
use cosmic::{Element, Renderer, Theme};

/// Wraps a text editor and sends [`Action::Drag`] while the mouse is dragged after a
/// double- or triple-click inside it.
///
/// `padding` must be the editor's own padding: drag positions are relative to its
/// text area, as the editor's own are.
///
/// ```ignore
/// DragSelect::new(
///     text_editor(&content).on_action(Message::Edit).padding(padding),
///     padding,
///     Message::Edit,
/// )
/// ```
pub struct DragSelect<'a, Message> {
    content: Element<'a, Message>,
    padding: Padding,
    on_action: Box<dyn Fn(Action) -> Message + 'a>,
}

impl<'a, Message> DragSelect<'a, Message> {
    pub fn new(
        content: impl Into<Element<'a, Message>>,
        padding: impl Into<Padding>,
        on_action: impl Fn(Action) -> Message + 'a,
    ) -> Self {
        Self {
            content: content.into(),
            padding: padding.into(),
            on_action: Box::new(on_action),
        }
    }
}

/// Follows the left mouse button to tell when a word- or line-wise drag is going on.
#[derive(Debug, Default)]
struct DragTracker {
    /// The last press, to count double and triple clicks the way the editor does.
    last_click: Option<mouse::Click>,
    /// Whether the button is held after a double- or triple-click.
    dragging: bool,
}

impl DragTracker {
    /// Updates the tracker for `event`, with `position` the cursor position relative
    /// to the editor's text area, if the cursor is over the editor. Returns where to
    /// drag the selection to, if anywhere.
    fn update(&mut self, event: &Event, position: Option<Point>) -> Option<Point> {
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                // A press outside the editor leaves the editor's own click count
                // alone, so it must leave this one alone too.
                let position = position?;
                // Same rule as the editor's (distance and time since the last press),
                // so both agree on the kind of click.
                let click = mouse::Click::new(position, mouse::Button::Left, self.last_click);
                self.last_click = Some(click);
                self.dragging = click.kind() != click::Kind::Single;
                None
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                self.dragging = false;
                None
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) if self.dragging => position,
            _ => None,
        }
    }
}

impl<Message> Widget<Message, Theme, Renderer> for DragSelect<'_, Message> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<DragTracker>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(DragTracker::default())
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&mut self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_mut(&mut self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.content
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.content
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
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
        // The editor goes first, so a double-click selects the word before any drag.
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );

        let position = cursor
            .position_in(layout.bounds())
            .map(|position| position - Vector::new(self.padding.left, self.padding.top));
        let tracker = tree.state.downcast_mut::<DragTracker>();
        if let Some(position) = tracker.update(event, position) {
            shell.publish((self.on_action)(Action::Drag(position)));
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.content.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

impl<'a, Message: 'a> From<DragSelect<'a, Message>> for Element<'a, Message> {
    fn from(widget: DragSelect<'a, Message>) -> Self {
        Element::new(widget)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press() -> Event {
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
    }

    fn release() -> Event {
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
    }

    fn moved() -> Event {
        Event::Mouse(mouse::Event::CursorMoved {
            position: Point::ORIGIN,
        })
    }

    const AT: Point = Point::new(10.0, 10.0);
    const FAR: Point = Point::new(200.0, 40.0);

    /// Presses `count` times in quick succession at [`AT`], leaving the last held.
    fn clicks(count: usize) -> DragTracker {
        let mut tracker = DragTracker::default();
        for i in 0..count {
            if i > 0 {
                tracker.update(&release(), Some(AT));
            }
            assert_eq!(tracker.update(&press(), Some(AT)), None);
        }
        tracker
    }

    #[test]
    fn single_click_drag_is_left_to_the_editor() {
        let mut tracker = clicks(1);
        assert_eq!(tracker.update(&moved(), Some(FAR)), None);
    }

    #[test]
    fn release_ends_the_drag() {
        let mut tracker = clicks(2);
        tracker.update(&release(), Some(AT));
        assert_eq!(tracker.update(&moved(), Some(FAR)), None);
    }

    #[test]
    fn press_outside_does_not_count_as_a_click() {
        let mut tracker = clicks(1);
        tracker.update(&release(), Some(AT));
        tracker.update(&press(), None);
        tracker.update(&release(), None);
        // Still the second press in a row at the same place: a double-click.
        tracker.update(&press(), Some(AT));
        assert_eq!(tracker.update(&moved(), Some(FAR)), Some(FAR));
    }
}

/// Drives the real widget around a real text editor, without a window.
#[cfg(test)]
mod ui_tests {
    use super::*;
    use cosmic::iced::Pixels;
    use cosmic::iced::advanced::clipboard;
    use cosmic::iced::advanced::renderer::Headless;
    use cosmic::iced::runtime::user_interface::{Cache, UserInterface};
    use cosmic::iced::widget::text_editor as editor;
    use cosmic::iced::widget::text_editor::Content;

    const PADDING: f32 = 5.0;

    struct Harness {
        renderer: Renderer,
        content: Content<Renderer>,
        cache: Cache,
    }

    impl Harness {
        fn new(text: &str) -> Self {
            let renderer = cosmic::iced::futures::executor::block_on(Renderer::new(
                cosmic::font::mono(),
                Pixels(16.0),
                Some("tiny-skia"),
            ))
            .expect("headless renderer");
            Self {
                renderer,
                content: Content::with_text(text),
                cache: Cache::new(),
            }
        }

        /// Sends `event` with the cursor at `at`, and applies the actions it causes.
        fn send(&mut self, at: Point, event: mouse::Event) {
            let element: Element<'_, Action> = DragSelect::new(
                editor(&self.content)
                    .on_action(|action| action)
                    .padding(PADDING),
                PADDING,
                |action| action,
            )
            .into();
            let mut ui = UserInterface::build(
                element,
                Size::new(400.0, 200.0),
                std::mem::take(&mut self.cache),
                &mut self.renderer,
            );
            let mut actions = Vec::new();
            ui.update(
                &[Event::Mouse(event)],
                mouse::Cursor::Available(at),
                &mut self.renderer,
                &mut clipboard::Null,
                &mut actions,
            );
            self.cache = ui.into_cache();
            for action in actions {
                self.content.perform(action);
            }
        }

        /// Presses `count` times in quick succession at `at`, leaving the last held.
        fn clicks(&mut self, at: Point, count: usize) {
            self.send(at, mouse::Event::CursorMoved { position: at });
            for i in 0..count {
                if i > 0 {
                    self.send(at, mouse::Event::ButtonReleased(mouse::Button::Left));
                }
                self.send(at, mouse::Event::ButtonPressed(mouse::Button::Left));
            }
        }

        fn drag_to(&mut self, to: Point) {
            self.send(to, mouse::Event::CursorMoved { position: to });
        }

        fn selection(&self) -> Option<String> {
            self.content.selection()
        }
    }

    #[test]
    fn drag_after_double_click_selects_whole_words() {
        let text = "alpha beta gamma delta";
        let mut harness = Harness::new(text);
        harness.clicks(Point::new(15.0, 10.0), 2);
        assert_eq!(harness.selection().as_deref(), Some("alpha"));

        // Somewhere past the first word, most likely inside one: the selection
        // still covers whole words only.
        harness.drag_to(Point::new(120.0, 10.0));
        let selection = harness.selection().expect("a selection");
        let words: Vec<_> = text.split(' ').collect();
        let whole_words = (2..=words.len()).any(|n| selection == words[..n].join(" "));
        assert!(whole_words, "selection {selection:?} is not whole words");
    }

    #[test]
    fn drag_after_triple_click_selects_whole_lines() {
        let mut harness = Harness::new("one two\nthree four\nfive");
        harness.clicks(Point::new(30.0, 10.0), 3);
        assert_eq!(harness.selection().as_deref(), Some("one two"));

        // Into the start of the second line.
        harness.drag_to(Point::new(15.0, 30.0));
        assert_eq!(harness.selection().as_deref(), Some("one two\nthree four"));
    }
}
