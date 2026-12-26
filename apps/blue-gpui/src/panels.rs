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

pub struct Output {
    pub(crate) focus: FocusHandle,
    published: (u64, LogPosition),
    cleared: (u64, LogPosition),
    selected: bool,
    status: String,
    heading: SharedString,
    messages: SharedString,
    failed: bool,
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
                this.heading = format!("blue-engine  /  {status}").into();
                this.status = status;
            }
            if changed {
                this.published = published;
                this.messages = player.output_since(this.cleared);
                this.selected = false;
            }
            this.failed = failed;
            cx.notify();
        });
        Self {
            focus: cx.focus_handle(),
            published: player.read(cx).output_position(),
            cleared: Default::default(),
            selected: false,
            heading: format!("blue-engine  /  {status}").into(),
            status,
            messages: player.read(cx).messages(),
            failed: player.read(cx).failed,
            diagnostics: Vec::new(),
            message: SharedString::default(),
            syntax: None,
            _subscription: subscription,
        }
    }

    fn copy(&self, cx: &mut Context<Self>) {
        if !self.messages.is_empty() {
            cx.write_to_clipboard(ClipboardItem::new_string(self.messages.to_string()));
        }
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        if !self.messages.is_empty() {
            self.cleared = self.published;
            self.messages = SharedString::default();
            self.selected = false;
            cx.notify();
        }
    }

    fn select_all(&mut self, cx: &mut Context<Self>) {
        if !self.messages.is_empty() && !self.selected {
            self.selected = true;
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
            "escape" if self.selected && m == Modifiers::default() => {
                self.selected = false;
                cx.notify();
            }
            _ => return,
        }
        window.prevent_default();
        cx.stop_propagation();
    }

    fn sync_project(&mut self, project: &ProjectEditor) -> bool {
        if self.diagnostics == project.diagnostics() && self.message == project.message {
            return false;
        }
        self.diagnostics.clear();
        self.diagnostics
            .extend(project.diagnostics().iter().map(SharedString::from));
        self.message = project.message.clone().into();
        true
    }

    pub fn observe_project(&mut self, project: &Entity<ProjectEditor>, cx: &mut Context<Self>) {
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
                this.syntax = Some(status);
                cx.notify();
            }
        })
        .detach();
    }
}

impl Render for Output {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let empty = self.messages.is_empty();
        let toolbar = div()
            .flex()
            .flex_none()
            .items_center()
            .gap_1()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_ellipsis()
                    .font_family(cx.theme().mono_font_family.clone())
                    .debug_selector(|| "output-status".into())
                    .text_color(if self.failed {
                        rgb(palette::DANGER)
                    } else {
                        rgb(palette::PRIMARY)
                    })
                    .child(self.heading.clone()),
            )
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
                        this.copy(cx);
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
            .overflow_y_scroll()
            .font_family(cx.theme().mono_font_family.clone())
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.focus.focus(window, cx);
                    if this.selected {
                        this.selected = false;
                        cx.notify();
                    }
                }),
            )
            .children(self.syntax.iter().map(|(label, color)| {
                div()
                    .debug_selector(|| "syntax-status".into())
                    .py_2()
                    .text_color(*color)
                    .child(label.clone())
            }))
            .when(!self.message.is_empty(), |view| {
                view.child(
                    div()
                        .debug_selector(|| "project-message".into())
                        .py_2()
                        .text_color(rgb(palette::WARNING))
                        .child(self.message.clone()),
                )
            })
            .children(self.diagnostics.iter().map(|message| {
                div()
                    .debug_selector(|| "project-diagnostics".into())
                    .pt_2()
                    .text_color(rgb(palette::WARNING))
                    .child(message.clone())
            }))
            .child(
                div()
                    .debug_selector(|| "output-messages".into())
                    .py_2()
                    .blue_text(TextRole::Body)
                    .when(self.selected, |el| el.bg(rgba(palette::SELECTION)))
                    .child(self.messages.clone()),
            );
        div()
            .id("output-log")
            .debug_selector(|| "output-log".into())
            .role(accesskit::Role::Log)
            .key_context("OutputLog")
            .aria_label("Engine output")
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
            .on_action(cx.listener(|this, _: &crate::ClearOutput, _, cx| this.clear(cx)))
            .on_action(cx.listener(|this, _: &input::Copy, _, cx| this.copy(cx)))
            .on_action(cx.listener(|this, _: &input::SelectAll, _, cx| this.select_all(cx)))
            .child(toolbar)
            .child(log)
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
                .child("No GenericScore selected.");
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
                    .child(div().px_3().py_1().min_w_0().truncate().child(format!(
                        "{}   {}  ·  GenericScore",
                        index + 1,
                        target.name
                    )))
                    .children(button),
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
