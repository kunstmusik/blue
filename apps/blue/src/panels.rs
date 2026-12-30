use crate::engine::LogPosition;
use crate::style::{BlueButton, BlueTypography, TextRole};
use crate::style::{palette, unit};
use crate::workbench::{
    pattern_editor::PatternEditor, piano_roll::PianoRollEditor, score_preview,
    sound_object_editor::SoundObjectEditor,
};
use crate::{editor::Source, engine::Player, project::ProjectEditor};
use gpui_kit::base::ElementExt;
use gpui_kit::component::input::{Editor, EditorState, GutterStyle};
use gpui_kit::component::{
    Disableable, Sizable,
    button::{Button, ButtonVariants},
    input,
};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{component::ActiveTheme, *};
use std::{cell::Cell, rc::Rc};

#[cfg(test)]
mod output_tests;
mod project_messages;
mod selection;
use selection::{Drag, Layouts, Stream};

enum OutputTarget {
    Notice,
    Bottom,
}

pub struct Output {
    pub(crate) focus: FocusHandle,
    published: (u64, LogPosition),
    cleared: (u64, LogPosition),
    selected: Option<(Stream, std::ops::Range<usize>)>,
    drag: Option<Drag>,
    layouts: Layouts,
    scroll: ScrollHandle,
    line_height: Pixels,
    has_notice: bool,
    target: Option<OutputTarget>,
    status: String,
    heading: SharedString,
    messages: SharedString,
    failed: bool,
    project: project_messages::ProjectMessages,
    diagnostics: Vec<SharedString>,
    message: SharedString,
    syntax: Option<(String, Rgba)>,
    _subscription: Subscription,
}

impl Output {
    pub fn new(player: &Entity<Player>, cx: &mut Context<Self>) -> Self {
        let status = player.read(cx).status();
        let subscription = cx.observe(player, |this, player, cx| {
            let player = player.read(cx);
            let status = player.status();
            let published = player.output_position();
            let changed = this.published != published;
            let failed = player.failed;
            if this.status == status && !changed && this.failed == failed {
                return;
            }
            if this.status != status {
                this.discard_stream(Stream::Status);
                this.heading = format!("blue-engine  /  {status}").into();
                this.status = status;
            }
            if changed {
                this.publish(player);
            }
            this.failed = failed;
            cx.notify();
        });
        Self {
            focus: cx.focus_handle(),
            published: player.read(cx).output_position(),
            cleared: Default::default(),
            selected: None,
            drag: None,
            layouts: Layouts::default(),
            scroll: ScrollHandle::new(),
            has_notice: player.read(cx).has_output_notice(),
            target: if player.read(cx).has_output_notice() {
                Some(OutputTarget::Notice)
            } else {
                (!player.read(cx).messages().is_empty()).then_some(OutputTarget::Bottom)
            },
            line_height: px(TextRole::Body.line_height()),
            heading: format!("blue-engine  /  {status}").into(),
            status,
            messages: player.read(cx).messages(),
            failed: player.read(cx).failed,
            project: Default::default(),
            diagnostics: Vec::new(),
            message: SharedString::default(),
            syntax: None,
            _subscription: subscription,
        }
    }

    fn publish(&mut self, player: &Player) {
        let published = player.output_position();
        let messages = player.output_since(self.cleared);
        let offset = self.scroll.offset();
        let replaced = self.published.0 != published.0;
        self.has_notice = player.has_output_notice()
            && (published.0 != self.cleared.0 || published.1.has_notice_since(self.cleared.1));
        // Electron OutputPanel pauses for selection and follows within 40
        // logical pixels. GPUI applies the bottom request after layout.
        let near_end = self.scroll.max_offset().y + offset.y
            < self.line_height * (40. / TextRole::Body.line_height());
        if replaced
            || self.messages.is_empty()
            || (near_end && self.selected.is_none() && self.drag.is_none())
        {
            self.target = Some(
                if self.has_notice
                    && (replaced
                        || published.1.notice_changed(self.published.1)
                        || matches!(self.target, Some(OutputTarget::Notice)))
                {
                    OutputTarget::Notice
                } else {
                    OutputTarget::Bottom
                },
            );
        } else {
            // Rows are unwrapped. A notice can change height independently
            // of the bounded byte stream. Count even identical repeated lines.
            let rows = |s: &str| s.bytes().filter(|&b| b == b'\n').count() as i64;
            let lost = rows(&self.messages) + published.1.appended_lines(self.published.1) as i64
                - rows(&messages);
            let mut x = offset.x;
            // Horizontal scroll is shared by all rows. Offset a truncated
            // line only when it contains the reader's current anchor.
            let reading = if let Some(drag) = &self.drag {
                (drag.stream == Stream::Engine).then_some(drag.anchor.start)
            } else if let Some((stream, range)) = &self.selected {
                (*stream == Stream::Engine).then_some(range.start)
            } else {
                (!self.messages.contains('\n')).then_some(self.messages.len())
            };
            if x < px(0.)
                && !self.project.visible
                && let Some(anchor) = reading
                && let Some(prefix) = published.1.discarded_prefix(
                    self.published.1,
                    self.cleared.1,
                    &self.messages,
                    anchor,
                )
                && let Some(width) = self.layouts.removed_width(prefix)
            {
                x = (x + width).min(px(0.));
            }
            if lost != 0 || x != offset.x {
                let y = (offset.y + self.line_height * lost as f32).min(px(0.));
                self.scroll.set_offset(point(x, y));
            }
        }
        if replaced {
            self.discard_stream(Stream::Engine);
            self.cleared = Default::default();
            self.scroll.set_offset(point(px(0.), px(0.)));
        } else {
            let retain = |range| {
                player.retained_output(
                    self.cleared.1,
                    self.published.1,
                    &self.messages,
                    &messages,
                    range,
                )
            };
            if let Some((Stream::Engine, range)) = &self.selected {
                self.selected = retain(range.clone()).map(|range| (Stream::Engine, range));
            }
            // The press precedes the first movement. Its anchor can be
            // empty, or a whole word that a reverse drag must still include.
            if let Some(drag) = self
                .drag
                .as_mut()
                .filter(|drag| drag.stream == Stream::Engine)
            {
                if let Some(anchor) = retain(drag.anchor.clone()) {
                    drag.anchor = anchor;
                } else {
                    self.drag = None;
                }
            }
        }
        self.published = published;
        self.messages = messages;
    }

    pub(crate) fn copy(&self, cx: &mut Context<Self>) {
        if let Some((stream, range)) = &self.selected {
            if let Some(text) = self
                .stream(*stream)
                .and_then(|text| text.get(range.clone()))
            {
                cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
            }
        } else {
            self.copy_all(cx);
        }
    }

    fn copy_all(&self, cx: &mut Context<Self>) {
        let text = if self.project.visible {
            &self.project.text
        } else {
            &self.messages
        };
        if !text.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(text.to_string()));
        }
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        if !self.project.visible && !self.messages.is_empty() {
            self.cleared = self.published;
            self.has_notice = false;
            self.target = None;
            self.messages = SharedString::default();
            self.discard_stream(Stream::Engine);
            self.scroll.set_offset(point(px(0.), px(0.)));
            cx.notify();
        }
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        self.drag = None;
        let target = if self.project.visible {
            Stream::Project
        } else {
            Stream::Engine
        };
        if let Some(text) = self.stream(target).filter(|text| !text.is_empty()) {
            self.selected = Some((target, 0..text.len()));
            cx.notify();
        }
    }

    fn key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let m = event.keystroke.modifiers;
        let command = if cfg!(target_os = "macos") {
            m.platform
        } else {
            m.control
        };
        let shortcut = command && !m.shift && !m.alt;
        match event.keystroke.key.as_str() {
            "a" if shortcut => self.select_all(cx),
            "c" if shortcut => self.copy(cx),
            "escape"
                if (self.selected.is_some() || self.drag.is_some())
                    && m == Modifiers::default() =>
            {
                self.drag = None;
                self.selected = None;
                cx.notify();
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn sync_project(&mut self, project: &ProjectEditor) -> bool {
        let diagnostics = &project.diagnostics()[project.load_warnings().len()..];
        if self.diagnostics == diagnostics && self.message == project.message {
            return false;
        }
        if self.message != project.message {
            self.discard_stream(Stream::Message);
        }
        for i in 0..self.diagnostics.len() {
            if diagnostics.get(i).map(String::as_str) != Some(self.diagnostics[i].as_ref()) {
                self.discard_stream(Stream::Diagnostic(i));
            }
        }
        self.diagnostics.clear();
        self.diagnostics
            .extend(diagnostics.iter().map(SharedString::from));
        self.message = project.message.clone().into();
        true
    }

    pub fn observe_project(&mut self, project: &Entity<ProjectEditor>, cx: &mut Context<Self>) {
        let warnings = project.read(cx).load_warnings();
        self.project.count = warnings.len();
        self.project.text = warnings.join("\n\n").into();
        self.sync_project(project.read(cx));
        cx.observe(project, |this, project, cx| {
            if this.sync_project(project.read(cx)) {
                cx.notify();
            }
        })
        .detach();
    }

    pub fn observe_source(&mut self, source: &Entity<Source>, cx: &mut Context<Self>) {
        self.syntax = Some(source.read(cx).status());
        cx.observe(source, |this, source, cx| {
            let status = source.read(cx).status();
            if this.syntax.as_ref() != Some(&status) {
                this.discard_stream(Stream::Syntax);
                this.syntax = Some(status);
                cx.notify();
            }
        })
        .detach();
    }
}

impl Render for Output {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.line_height =
            window.pixel_snap(unit(TextRole::Body.line_height()).to_pixels(window.rem_size()));
        self.check_drag_host(window);
        self.layouts.reset();
        let root = div()
            .id("output-log")
            .debug_selector(|| "output-log".into())
            .role(accesskit::Role::Log)
            .key_context("OutputLog")
            .aria_label(if self.project.visible {
                "Project Messages"
            } else {
                "Engine output"
            })
            .track_focus(&self.focus)
            .tab_index(0)
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .bg(rgb(palette::BACKGROUND))
            .border_1()
            .border_color(rgb(palette::BACKGROUND))
            .focus_visible(|style| style.border_color(rgb(palette::FOCUS)))
            .p_2()
            .on_key_down(cx.listener(Self::key))
            .child(Self::capture_selection(cx))
            .on_action(cx.listener(|this, _: &crate::ClearOutput, _, cx| this.clear(cx)))
            .on_action(cx.listener(|this, _: &input::Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &input::SelectAll, _, cx| this.select_all(cx)))
            .children(self.message_controls(cx));
        if self.project.visible {
            return root.child(self.project_log(cx));
        }
        // Resolve once per frame so an append and notice arriving together
        // cannot leave competing scroll requests in GPUI.
        match self.target.take() {
            Some(OutputTarget::Notice) => self.scroll.scroll_to_top_of_item(
                usize::from(self.syntax.is_some())
                    + usize::from(!self.message.is_empty())
                    + self.diagnostics.len(),
            ),
            Some(OutputTarget::Bottom) => self.scroll.scroll_to_bottom(),
            None => {}
        }
        let empty = self.messages.is_empty();
        let toolbar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(
                self.selectable(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .font_family(cx.theme().mono_font_family.clone())
                        .debug_selector(|| "output-status".into())
                        .text_color(if self.failed {
                            rgb(palette::DANGER)
                        } else {
                            rgb(palette::PRIMARY)
                        }),
                    Stream::Status,
                    self.heading.clone(),
                    cx,
                ),
            )
            .when(self.has_notice, |toolbar| {
                toolbar.child(
                    Button::new("output-notice")
                        .debug_selector(|| "output-notice".into())
                        .ghost()
                        .xsmall()
                        .blue_label_role("Notice", TextRole::Callout)
                        .accessibility_label("Show latest engine notice")
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.focus.focus(window, cx);
                            this.target = Some(OutputTarget::Notice);
                            cx.notify();
                        })),
                )
            })
            .child(
                Button::new("output-copy")
                    .debug_selector(|| "output-copy".into())
                    .ghost()
                    .xsmall()
                    .blue_label_role("Copy All", TextRole::Callout)
                    .accessibility_label("Copy all engine output")
                    .disabled(empty)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.focus.focus(window, cx);
                        this.copy_all(cx);
                    })),
            )
            .child(
                Button::new("output-clear")
                    .debug_selector(|| "output-clear".into())
                    .ghost()
                    .xsmall()
                    .blue_label_role("Clear", TextRole::Callout)
                    .accessibility_label("Clear engine output")
                    .disabled(empty)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.focus.focus(window, cx);
                        this.clear(cx);
                    })),
            );
        let log = div()
            .id("output-scroll")
            .flex_1()
            .min_h_0()
            .track_scroll(&self.scroll)
            .overflow_scroll()
            .flex()
            .flex_col()
            .items_start()
            .font_family(cx.theme().mono_font_family.clone())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.focus.focus(window, cx);
                    this.drag = None;
                    if this.selected.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .children(self.syntax.iter().map(|(label, color)| {
                self.selectable(
                    div()
                        .debug_selector(|| "syntax-status".into())
                        .flex_none()
                        .w_full()
                        .py_2()
                        .text_color(*color),
                    Stream::Syntax,
                    label.clone().into(),
                    cx,
                )
            }))
            .when(!self.message.is_empty(), |view| {
                view.child(
                    self.selectable(
                        div()
                            .debug_selector(|| "project-message".into())
                            .flex_none()
                            .w_full()
                            .py_2()
                            .text_color(rgb(palette::WARNING)),
                        Stream::Message,
                        self.message.clone(),
                        cx,
                    ),
                )
            })
            .children(self.diagnostics.iter().enumerate().map(|(i, message)| {
                self.selectable(
                    div()
                        .debug_selector(|| "project-diagnostics".into())
                        .flex_none()
                        .w_full()
                        .pt_2()
                        .text_color(rgb(palette::WARNING)),
                    Stream::Diagnostic(i),
                    message.clone(),
                    cx,
                )
            }))
            .child(
                self.selectable(
                    div()
                        .debug_selector(|| "output-messages".into())
                        // Let ScrollHandle measure the full unwrapped line width.
                        .flex_none()
                        .py_2()
                        .blue_text(TextRole::Body)
                        .whitespace_nowrap(),
                    Stream::Engine,
                    self.messages.clone(),
                    cx,
                ),
            );
        root.child(toolbar).child(log)
    }
}

// The view never owns a second copy of the score. History and selection can
// replace the draft while the pane is hidden behind Output or in another dock.
pub struct ScoreEditor {
    project: Entity<ProjectEditor>,
    viewport: CodeViewport,
    pattern: Entity<PatternEditor>,
    piano_roll: Entity<PianoRollEditor>,
    sound_object: Entity<SoundObjectEditor>,
}

impl EventEmitter<score_preview::Request> for ScoreEditor {}

impl ScoreEditor {
    pub fn new(
        project: Entity<ProjectEditor>,
        pattern: Entity<PatternEditor>,
        piano_roll: Entity<PianoRollEditor>,
        sound_object: Entity<SoundObjectEditor>,
        cx: &mut Context<Self>,
    ) -> Self {
        // Picking a placed object switches editors without replacing the text draft.
        cx.observe(&project, |_, _, cx| cx.notify()).detach();
        cx.observe(&sound_object, |editor, _, cx| {
            // A rejected stale draft stays visible until explicitly cancelled.
            if editor.project.read(cx).inspected_sound_object().is_none() {
                cx.notify();
            }
        })
        .detach();
        Self {
            project,
            pattern,
            piano_roll,
            sound_object,
            viewport: Default::default(),
        }
    }
}

impl Render for ScoreEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = self.project.read(cx);
        let selected = p.selected_phrase();
        let panel = div().size_full().flex().flex_col().bg(rgb(palette::CANVAS));
        if p.inspected_piano_roll().is_some() {
            return panel.child(self.piano_roll.clone());
        }
        if p.inspected_sound_object().is_some()
            || p.inspected_machine().is_some()
            || p.inspected_poly().is_some()
            || self.sound_object.read(cx).has_track_clip()
            || self.sound_object.read(cx).has_draft(cx)
        {
            return panel.child(self.sound_object.clone());
        }
        if p.inspected_pattern().is_some() {
            return panel.child(self.pattern.clone());
        }
        let (Some(draft), Some((index, target))) = (&p.draft, selected) else {
            return panel
                .debug_selector(|| "project-score-empty".into())
                .items_center()
                .justify_center()
                .px_4()
                .text_center()
                .text_color(cx.theme().muted_foreground)
                .child("No Generic Score selected.");
        };
        let revision = p.history().map(|history| history.document().revision());
        let target_id = target.id.clone();
        let button = revision.map(|revision| {
            let target = target_id.clone();
            score_preview::button("generic-score-test", &target, revision).on_click(cx.listener(
                move |_, _, window, cx| {
                    score_preview::Request::emit(
                        score_preview::EditorKind::Generic,
                        &target,
                        revision,
                        window,
                        cx,
                    );
                },
            ))
        });
        panel
            .on_key_down(cx.listener(move |_, event: &KeyDownEvent, window, cx| {
                let key = &event.keystroke;
                if key.key == "t"
                    && !key.modifiers.shift
                    && !key.modifiers.alt
                    && if cfg!(target_os = "macos") {
                        key.modifiers.platform && !key.modifiers.control
                    } else {
                        key.modifiers.control && !key.modifiers.platform
                    }
                    && let Some(revision) = revision
                {
                    cx.stop_propagation();
                    score_preview::Request::emit(
                        score_preview::EditorKind::Generic,
                        &target_id,
                        revision,
                        window,
                        cx,
                    );
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(unit(4.))
                    .pr(unit(8.))
                    .min_h_0()
                    .overflow_hidden()
                    .bg(rgb(palette::PANEL_HEADER))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(
                        div()
                            .px_3()
                            .py_1()
                            .min_w_0()
                            .truncate()
                            .child(score_heading(index, &target.name)),
                    )
                    .children(button),
            )
            .child(
                self.viewport
                    .element(&draft.score, "Selected Generic Score")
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
        self.element_with(editor, label, |editor| editor)
    }

    pub fn element_with(
        &self,
        editor: &Entity<EditorState>,
        label: &'static str,
        style: impl FnOnce(Editor) -> Editor,
    ) -> Div {
        let last = self.last.clone();
        let editor = editor.clone();
        div()
            .flex_1()
            .min_h(rems(1.25))
            .child(style(
                Editor::new(&editor)
                    .aria_label(label)
                    .bordered(false)
                    .h(relative(1.))
                    .gutter_style(GutterStyle::default().with_gap(unit(6.)))
                    .blue_text(TextRole::Body),
            ))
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

fn score_heading(index: usize, name: &str) -> String {
    format!("{}   {name}  ·  Generic Score", index + 1)
}

#[cfg(test)]
mod wording {
    use super::score_heading;

    #[test]
    fn score_heading_preserves_an_authored_type_name() {
        assert_eq!(
            score_heading(0, "GenericScore"),
            "1   GenericScore  ·  Generic Score"
        );
    }
}
