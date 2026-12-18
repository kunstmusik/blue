use crate::{editor::Source, engine::Player, project::Preview};
use gpui_kit::base::ElementExt;
use gpui_kit::component::input::{Editor, EditorState, GutterStyle};
use gpui_kit::{component::ActiveTheme, *};
use std::{cell::Cell, rc::Rc};

pub struct Output(pub Entity<Player>);

impl Render for Output {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.0.read(cx);
        div()
            .id("output-log")
            .overflow_y_scroll()
            .size_full()
            .p_3()
            .child(
                div()
                    .debug_selector(|| "output-status".into())
                    .text_color(if player.failed {
                        rgb(0xf87171)
                    } else {
                        rgb(0x6b9ee8)
                    })
                    .child(format!("blue-engine  /  {}", player.status())),
            )
            .child(
                div()
                    .debug_selector(|| "output-messages".into())
                    .py_2()
                    .text_size(cx.theme().mono_font_size * (12. / 13.))
                    .child(player.messages()),
            )
            .bg(rgb(0x0d0d1a))
            .font_family(cx.theme().mono_font_family.clone())
    }
}

pub struct Syntax(pub Entity<Source>);

impl Render for Syntax {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let source = self.0.read(cx);
        let (label, color) = source.status();
        div()
            .id("syntax-details")
            .overflow_y_scroll()
            .size_full()
            .p_3()
            .bg(rgb(0x0d0d1a))
            .font_family(cx.theme().mono_font_family.clone())
            .child(div().truncate().child(source.name.clone()))
            .child(div().py_2().text_color(color).child(label))
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child("Tree-sitter  /  Csound"),
            )
    }
}

// The view never owns a second copy of the score. History and selection can
// replace the draft while the pane is hidden behind Output or in another dock.
pub struct ScoreEditor {
    project: Entity<Preview>,
    viewport: CodeViewport,
}

impl ScoreEditor {
    pub fn new(project: Entity<Preview>, cx: &mut Context<Self>) -> Self {
        cx.observe(&project, |_, _, cx| cx.notify()).detach();
        Self {
            project,
            viewport: Default::default(),
        }
    }
}

impl Render for ScoreEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.project.read(cx);
        let selected = p.selected_phrase();
        let panel = div().size_full().flex().flex_col().bg(rgb(0x0d0d1a));
        let (Some(draft), Some((index, target))) = (&p.draft, selected) else {
            return panel
                .debug_selector(|| "project-score-empty".into())
                .items_center()
                .justify_center()
                .px_4()
                .text_center()
                .text_color(cx.theme().muted_foreground)
                .child("No GenericScore selected.");
        };
        panel
            .child(
                div()
                    .min_h_0()
                    .overflow_hidden()
                    .truncate()
                    .bg(rgb(0x151f36))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(div().px_3().py_1().truncate().child(format!(
                        "{}   {}  ·  GenericScore",
                        index + 1,
                        target.name
                    ))),
            )
            .child(
                self.viewport
                    .element(&draft.score, "Selected GenericScore")
                    .debug_selector(|| "project-score".into()),
            )
    }
}

#[derive(Clone, Copy, PartialEq)]
struct CodeLayout {
    editor: EntityId,
    size: Size<Pixels>,
    rem: Pixels,
    check_row: bool,
}

/// A zoom or splitter drag can move an unchanged caret past the gutter or
/// outside the viewport. Correct that once per layout so manual scrolls stick.
#[derive(Default)]
pub struct CodeViewport {
    last: Rc<Cell<Option<CodeLayout>>>,
}

impl CodeViewport {
    pub fn element(&self, editor: &Entity<EditorState>, label: &'static str) -> Div {
        let last = self.last.clone();
        let editor = editor.clone();
        div()
            .flex_1()
            .min_h(rems(1.25))
            .child(
                Editor::new(&editor)
                    .aria_label(label)
                    .bordered(false)
                    .h(relative(1.))
                    .gutter_style(GutterStyle::default().with_gap(rems(6. / 16.))),
            )
            .on_prepaint(move |bounds, window, cx| {
                if !editor.focus_handle(cx).is_focused(window) {
                    last.set(None);
                    return;
                }
                let layout = CodeLayout {
                    editor: editor.entity_id(),
                    size: bounds.size,
                    rem: window.rem_size(),
                    check_row: false,
                };
                let old = last.replace(Some(layout));
                if old == Some(layout) {
                    return;
                }
                let check_row = CodeLayout {
                    check_row: true,
                    ..layout
                };
                let margin = window.rem_size() * 0.25;
                // Wait for the current gutter width and vertical scroll to settle.
                cx.defer(move |cx| {
                    if last.get() != Some(layout) {
                        return;
                    }
                    editor.update(cx, |e, cx| {
                        let Some(frame) = e.prepaint_caret_geometry() else {
                            return;
                        };
                        let caret = frame.cursor_bounds();
                        let viewport = frame.input_bounds();
                        let left = viewport.left() + e.line_number_width();
                        let mut offset = e.scroll_offset();
                        if caret.right() > viewport.right() {
                            offset.x -= caret.right() - viewport.right() + margin;
                        } else if caret.left() < left {
                            offset.x += left - caret.left() + margin;
                        }
                        // Kit's input can be taller than its dock at high zoom.
                        // Limit the margin to the free space in the visible row.
                        let top = viewport.top().max(bounds.top());
                        let bottom = viewport.bottom().min(bounds.bottom());
                        let space = (bottom - top - caret.size.height).max(px(0.));
                        let vertical_margin = margin.min(space * 0.5);
                        if caret.bottom() > bottom {
                            offset.y -= caret.bottom() - bottom + vertical_margin;
                        } else if caret.top() < top {
                            offset.y += top - caret.top() + vertical_margin;
                        }
                        if offset != e.scroll_offset() {
                            // Only visible rows are shaped. After a vertical jump,
                            // recheck the real column once the caret row is laid out.
                            if offset.y != e.scroll_offset().y && old != Some(check_row) {
                                last.set(Some(check_row));
                            }
                            e.set_scroll_offset(offset, cx);
                        }
                    });
                });
            })
    }
}
