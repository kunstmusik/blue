//! Selection belongs to one Output and one text surface. Retain byte offsets,
//! never pixel positions, across redraws. GPUI shapes and scrolls the text.
use super::*;
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stream {
    Engine,
    Status,
    Syntax,
    Message,
    Diagnostic(usize),
    Project,
}

pub(super) struct Drag {
    pub(super) stream: Stream,
    pub(super) anchor: Range<usize>,
    host: AnyWindowHandle,
    last: Point<Pixels>,
    _guards: [Subscription; 3],
}

#[derive(Default)]
pub(super) struct Layouts {
    rows: std::cell::RefCell<Vec<(Stream, SharedString, TextLayout)>>,
    status: Rc<Cell<Bounds<Pixels>>>,
}

impl Layouts {
    pub(super) fn removed_width(&self, range: Range<usize>) -> Option<Pixels> {
        let rows = self.rows.borrow();
        let (_, _, layout) = rows.iter().find(|(id, _, _)| *id == Stream::Engine)?;
        Some(layout.position_for_index(range.end)?.x - layout.position_for_index(range.start)?.x)
    }

    pub(super) fn reset(&self) {
        self.rows.borrow_mut().clear();
    }
}

fn word(text: &str, at: usize) -> Range<usize> {
    text.split_word_bound_indices()
        .find(|(offset, word)| (*offset..*offset + word.len()).contains(&at))
        .map_or(at..at, |(offset, word)| offset..offset + word.len())
}

impl Output {
    pub(super) fn stream(&self, stream: Stream) -> Option<&str> {
        Some(match stream {
            Stream::Engine => &self.messages,
            Stream::Status => &self.heading,
            Stream::Syntax => &self.syntax.as_ref()?.0,
            Stream::Message => &self.message,
            Stream::Diagnostic(index) => self.diagnostics.get(index)?,
            Stream::Project => &self.project.text,
        })
    }

    pub(super) fn discard_stream(&mut self, stream: Stream) {
        if self.selected.as_ref().is_some_and(|(id, _)| *id == stream) {
            self.selected = None;
        }
        if self.drag.as_ref().is_some_and(|drag| drag.stream == stream) {
            self.drag = None;
        }
    }

    pub(super) fn selectable(
        &self,
        view: Div,
        stream: Stream,
        text: SharedString,
        cx: &Context<Self>,
    ) -> Div {
        let selected = self.selected.as_ref().filter(|(id, _)| *id == stream);
        let styled = StyledText::new(text.clone()).with_highlights(selected.map(|(_, range)| {
            (
                range.clone(),
                HighlightStyle {
                    background_color: Some(rgb(palette::TEXT_SELECTION).into()),
                    ..crate::style::text_selection::foreground()
                },
            )
        }));
        let layout = styled.layout().clone();
        self.layouts
            .rows
            .borrow_mut()
            .push((stream, text.clone(), layout.clone()));
        let status = self.layouts.status.clone();
        view.when(stream == Stream::Status, |view| {
            view.on_prepaint(move |bounds, _, _| status.set(bounds))
        })
        .cursor_text()
        .child(styled)
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                if this.stream(stream) != Some(text.as_ref()) || text.is_empty() {
                    return;
                }
                this.focus.focus(window, cx);
                let visible = this.visible_text(stream, &layout, &text);
                let at = index(&layout, visible, event.position);
                let anchor = if event.click_count == 2 {
                    word(visible, at)
                } else {
                    at..at
                };
                this.selected = (!anchor.is_empty()).then(|| (stream, anchor.clone()));
                let host = window.window_handle();
                let blur = cx.on_blur(&this.focus, window, |this, _, _| this.drag = None);
                let activation = cx.observe_window_activation(window, |this, window, _| {
                    if !window.is_window_active() {
                        this.drag = None;
                    }
                });
                let owner = cx.weak_entity();
                let closed = cx.on_window_closed(move |cx, id| {
                    if id == host.window_id() {
                        let _ = owner.update(cx, |this, _| this.drag = None);
                    }
                });
                this.drag = Some(Drag {
                    stream,
                    anchor,
                    host,
                    last: event.position,
                    _guards: [blur, activation, closed],
                });
                cx.stop_propagation();
                cx.notify();
            }),
        )
    }

    pub(crate) fn cancel_selection_drag(&mut self) {
        self.drag = None;
    }

    pub(super) fn check_drag_host(&mut self, window: &Window) {
        if self.drag.as_ref().is_some_and(|drag| {
            drag.host != window.window_handle() || !self.focus.is_focused(window)
        }) {
            self.drag = None;
        }
    }

    // Window capture includes fast releases and movement outside the root,
    // but only the host of the current gesture can advance it.
    pub(super) fn capture_selection(cx: &Context<Self>) -> impl IntoElement + use<> {
        let owner = cx.weak_entity();
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let host = window.window_handle();
                let active = move |cx: &App| {
                    owner.upgrade().filter(|entity| {
                        entity
                            .read(cx)
                            .drag
                            .as_ref()
                            .is_some_and(|drag| drag.host == host)
                    })
                };
                let moving = active.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && let Some(owner) = moving(cx)
                    {
                        owner.update(cx, |this, cx| {
                            if event.pressed_button == Some(MouseButton::Left) {
                                this.extend_selection(event.position, window, cx);
                            } else {
                                this.drag = None;
                            }
                        });
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture
                        && event.button == MouseButton::Left
                        && let Some(owner) = active(cx)
                    {
                        owner.update(cx, |this, cx| {
                            this.extend_selection(event.position, window, cx);
                            this.drag = None;
                        });
                    }
                });
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size(px(0.))
    }

    fn visible_text<'a>(&self, stream: Stream, layout: &TextLayout, text: &'a str) -> &'a str {
        if stream != Stream::Status {
            return text;
        }
        let bounds = self.layouts.status.get();
        let end = index(layout, text, point(bounds.right(), bounds.center().y));
        &text[..end]
    }

    fn extend_selection(
        &mut self,
        position: Point<Pixels>,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.check_drag_host(window);
        let Some(drag) = &mut self.drag else { return };
        // Layout can move under a stationary pointer as the log rolls.
        if position == drag.last {
            return;
        }
        drag.last = position;
        let stream = drag.stream;
        let anchor = drag.anchor.clone();
        let layouts = self.layouts.rows.borrow();
        let Some((_, text, layout)) = layouts.iter().find(|(id, _, _)| *id == stream) else {
            return;
        };
        if self.stream(stream) != Some(text.as_ref()) {
            return;
        }
        let end = index(layout, self.visible_text(stream, layout, text), position);
        let range = anchor.start.min(end)..anchor.end.max(end);
        let next = (!range.is_empty()).then_some((stream, range));
        if next != self.selected {
            self.selected = next;
            cx.notify();
        }
    }

    #[cfg(test)]
    pub(crate) fn message_point(&self, byte: usize) -> Option<Point<Pixels>> {
        self.text_point(Stream::Engine, byte)
    }

    #[cfg(test)]
    pub(super) fn text_point(&self, stream: Stream, byte: usize) -> Option<Point<Pixels>> {
        let layouts = self.layouts.rows.borrow();
        let (_, _, layout) = layouts.iter().find(|(id, _, _)| *id == stream)?;
        Some(layout.position_for_index(byte)? + point(px(0.25), layout.line_height() / 2.))
    }
}

fn index(layout: &TextLayout, text: &str, point: Point<Pixels>) -> usize {
    let index = layout.index_for_position(point).unwrap_or_else(|i| i);
    if index >= text.len() {
        return text.len();
    }
    text.grapheme_indices(true)
        .take_while(|(i, _)| *i <= index)
        .last()
        .map_or(0, |(i, _)| i)
}

#[cfg(test)]
mod tests {
    #[test]
    fn output_word_selection_keeps_combining_marks_and_emoji_sequences() {
        for token in ["cafe\u{301}", "👩‍🎨", "αβγ_42"] {
            let text = format!("  {token} end");
            for (offset, _) in token.char_indices() {
                assert_eq!(&text[super::word(&text, 2 + offset)], token);
            }
        }
    }
}
